//! 닫힌 단면 추출과 수밀 돌출 메시.

use crate::geom::{Aabb, EPS, Seg, left, path_area, signed_area};
use crate::{CadError, Document, EntityId, Geometry, Result, Vec2};
use glam::{DVec3, Vec3};
use rstar::{AABB, RTree, RTreeObject};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// 열린 선을 잇는 끝점 허용치(mm).
const JOIN_TOLERANCE: f64 = 1e-5;
/// 곡선 평탄화의 최대 현 오차(mm).
const CHORD_TOLERANCE: f64 = 0.01;

/// 평면 음영용으로 모서리마다 정점을 분리한 삼각형 메시. 좌표는 mm.
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub positions: Vec<DVec3>,
    pub normals: Vec<Vec3>,
    pub indices: Vec<u32>,
    /// 실제 윤곽과 날카로운 모서리.
    pub edges: Vec<[DVec3; 2]>,
    /// 윗면 캡이 차지하는 인덱스 구간. 2D 단면 채움에도 쓴다.
    pub top_cap: Range<usize>,
}

impl Mesh {
    pub fn triangles(&self) -> impl ExactSizeIterator<Item = [DVec3; 3]> {
        self.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| self.positions[i as usize]))
    }
    pub fn volume(&self) -> f64 {
        let origin = self.positions.first().copied().unwrap_or_default();
        self.triangles().map(|[a, b, c]| (a - origin).dot((b - origin).cross(c - origin))).sum::<f64>() / 6.0
    }
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let first = *self.positions.first()?;
        Some(self.positions.iter().fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p))))
    }
    /// 위치를 용접했을 때 모든 변을 정확히 두 면이 반대 방향으로 공유하는지 검사한다.
    pub fn is_watertight(&self) -> bool {
        let mut ids: HashMap<[u64; 3], u32> = HashMap::with_capacity(self.positions.len());
        let welded: Vec<u32> = self
            .positions
            .iter()
            .map(|p| {
                let key = [p.x, p.y, p.z].map(|v| (v + 0.0).to_bits());
                let next = ids.len() as u32;
                *ids.entry(key).or_insert(next)
            })
            .collect();
        let mut edges: HashMap<(u32, u32), u32> = HashMap::with_capacity(self.indices.len());
        for t in self.indices.as_chunks::<3>().0 {
            let v = t.map(|i| welded[i as usize]);
            for (a, b) in [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] {
                if a == b {
                    return false;
                }
                *edges.entry((a, b)).or_default() += 1;
            }
        }
        !edges.is_empty() && edges.iter().all(|(&(a, b), &n)| n == 1 && edges.get(&(b, a)) == Some(&1))
    }
}

/// 짝홀 규칙 포함 판정. `ring`은 닫힘 점을 반복하지 않아도 된다.
pub fn point_in_ring(ring: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    let mut b = match ring.last() {
        Some(&p) => p,
        None => return false,
    };
    for &a in ring {
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        b = a;
    }
    inside
}

/// 재질이 항상 진행 방향 왼쪽에 오도록 정렬한 평탄화 윤곽.
struct Ring {
    points: Vec<Vec2>,
    /// 변 i(점 i→i+1) 양끝의 바깥 법선.
    normals: Vec<[Vec2; 2]>,
    sharp: Vec<bool>,
}

impl Ring {
    fn flatten(segs: &[Seg]) -> Self {
        let (mut points, mut normals, mut sharp) = (vec![], vec![], vec![]);
        for (i, s) in segs.iter().enumerate() {
            let prev = &segs[(i + segs.len() - 1) % segs.len()];
            let n = s.divisions(CHORD_TOLERANCE);
            let outward = |t: f64| -left(s.tangent_at(t));
            for k in 0..n {
                let (t0, t1) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
                points.push(s.point_at(t0));
                normals.push([outward(t0), outward(t1)]);
                sharp.push(k == 0 && prev.tangent_at(1.0).dot(s.tangent_at(0.0)) < 0.9998);
            }
        }
        Self { points, normals, sharp }
    }
    fn len(&self) -> usize {
        self.points.len()
    }
    fn edge(&self, i: usize) -> (Vec2, Vec2) {
        (self.points[i], self.points[(i + 1) % self.len()])
    }
}

/// 문서에서 돌출 단면이 될 닫힌 윤곽을 모은다. `only`가 있으면 그 형상만 사용한다. 보조선은 언제나 제외한다.
pub fn profile_loops(doc: &Document, only: Option<&[EntityId]>) -> Result<Vec<Vec<Seg>>> {
    // 큰 도면에서 수천 개를 골라도 선택 수만큼 되풀이해 찾지 않는다.
    let only: Option<HashSet<EntityId>> = only.map(|ids| ids.iter().copied().collect());
    let mut loops = vec![];
    let mut open: Vec<Vec<Seg>> = vec![];
    for e in doc.entities() {
        let eligible = match &only {
            Some(ids) => ids.contains(&e.id),
            None => doc.layer(e.layer).is_some_and(|l| l.visible && l.extrudable),
        };
        if !eligible || e.construction || e.geometry.is_annotation() {
            continue;
        }
        if e.geometry.is_closed() {
            loops.push(e.geometry.segments());
        } else {
            let segs = e.geometry.segments();
            let joined = matches!(e.geometry, Geometry::Polyline { .. })
                && segs[0].start().distance(segs[segs.len() - 1].end()) <= JOIN_TOLERANCE;
            if joined { loops.push(segs) } else { open.push(segs) }
        }
    }
    loops.extend(chain(open)?);
    if loops.is_empty() {
        return Err(CadError::profile("돌출할 닫힌 윤곽이 없습니다"));
    }
    Ok(loops)
}

/// 열린 경로들의 끝점을 이어 닫힌 윤곽을 만든다.
fn chain(paths: Vec<Vec<Seg>>) -> Result<Vec<Vec<Seg>>> {
    // 이어지지 않은 경로라면 끝점이 두 개씩이다.
    let capacity = paths.len().saturating_mul(2);
    let mut nodes: HashMap<(i64, i64), Vec<usize>> = HashMap::with_capacity(capacity);
    let mut points: Vec<Vec2> = Vec::with_capacity(capacity);
    let mut links: Vec<Vec<usize>> = Vec::with_capacity(capacity);
    let mut node = |p: Vec2, path: usize| {
        let cell = |v: f64| (v / JOIN_TOLERANCE).floor() as i64;
        let (cx, cy) = (cell(p.x), cell(p.y));
        let found = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, cy + dy)))
            .filter_map(|c| nodes.get(&c))
            .flatten()
            .copied()
            .find(|&i| points[i].distance(p) <= JOIN_TOLERANCE);
        let id = found.unwrap_or_else(|| {
            points.push(p);
            links.push(vec![]);
            nodes.entry((cx, cy)).or_default().push(points.len() - 1);
            points.len() - 1
        });
        links[id].push(path);
        id
    };
    let ends: Vec<[usize; 2]> =
        paths.iter().enumerate().map(|(i, p)| [node(p[0].start(), i), node(p[p.len() - 1].end(), i)]).collect();
    for (id, l) in links.iter().enumerate() {
        let at = points[id];
        match l.len() {
            2 => {}
            1 => return Err(CadError::profile(format!("윤곽이 열려 있습니다: ({:.3}, {:.3})", at.x, at.y))),
            _ => return Err(CadError::profile(format!("윤곽이 갈라집니다: ({:.3}, {:.3})", at.x, at.y))),
        }
    }
    let mut used = vec![false; paths.len()];
    let mut loops = vec![];
    for first in 0..paths.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let mut segs = paths[first].clone();
        let mut at = ends[first][1];
        while at != ends[first][0] {
            let Some(&next) = links[at].iter().find(|&&p| !used[p]) else {
                return Err(CadError::profile("윤곽을 닫을 수 없습니다"));
            };
            used[next] = true;
            if ends[next][0] == at {
                segs.extend(&paths[next]);
                at = ends[next][1];
            } else {
                segs.extend(paths[next].iter().rev().map(Seg::reversed));
                at = ends[next][0];
            }
        }
        loops.push(segs);
    }
    Ok(loops)
}

struct Edge {
    ring: usize,
    index: usize,
    seg: Seg,
}

impl RTreeObject for Edge {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        let b = self.seg.bbox().inflate(EPS);
        AABB::from_corners(b.min.to_array(), b.max.to_array())
    }
}

/// 윤곽의 퇴화·자기 교차·상호 접촉을 거부한다.
fn check_rings(rings: &[Ring]) -> Result<()> {
    let mut edges = vec![];
    for (r, ring) in rings.iter().enumerate() {
        if ring.len() < 3 {
            return Err(CadError::profile("면적이 없는 윤곽입니다"));
        }
        for i in 0..ring.len() {
            let (a, b) = ring.edge(i);
            if a.distance(b) <= EPS {
                return Err(CadError::profile("길이가 0인 변이 있습니다"));
            }
            edges.push(Edge { ring: r, index: i, seg: Seg::line(a, b) });
        }
    }
    let tree = RTree::bulk_load(edges);
    for e in &tree {
        for o in tree.locate_in_envelope_intersecting(e.envelope()) {
            if (o.ring, o.index) <= (e.ring, e.index) {
                continue;
            }
            let n = rings[e.ring].len();
            let bad = if e.ring == o.ring && (o.index == e.index + 1 || (e.index == 0 && o.index == n - 1)) {
                // 이웃한 변은 공유점 외에서 만나면 안 된다. 되돌아 겹치는 경우만 문제가 된다.
                let (first, second) = if o.index == e.index + 1 { (e, o) } else { (o, e) };
                let (u, v) = (first.seg.tangent_at(0.0), second.seg.tangent_at(0.0));
                crate::geom::cross(u, v).abs() < 1e-9 && u.dot(v) < 0.0
            } else {
                touches(&e.seg, &o.seg)
            };
            if bad {
                let p = e.seg.point_at(0.5);
                return Err(CadError::profile(format!("윤곽이 교차하거나 맞닿습니다: ({:.3}, {:.3}) 부근", p.x, p.y)));
            }
        }
    }
    Ok(())
}

fn touches(a: &Seg, b: &Seg) -> bool {
    !a.intersect(b).is_empty()
        || [a.start(), a.end()].iter().any(|&p| b.distance(p) <= EPS)
        || [b.start(), b.end()].iter().any(|&p| a.distance(p) <= EPS)
}

/// 윤곽을 검증하고 외곽은 반시계, 구멍은 시계 방향으로 정렬한다.
fn build_rings(mut loops: Vec<Vec<Seg>>) -> Result<Vec<Ring>> {
    for segs in &mut loops {
        let area = path_area(segs);
        if area.abs() <= 1e-9 {
            return Err(CadError::profile("면적이 없는 윤곽입니다"));
        }
        if area < 0.0 {
            *segs = segs.iter().rev().map(Seg::reversed).collect();
        }
    }
    let rings: Vec<Ring> = loops.iter().map(|s| Ring::flatten(s)).collect();
    check_rings(&rings)?;
    let boxes: Vec<Aabb> = rings.iter().map(|r| Aabb::from_points(r.points.iter().copied())).collect();
    let is_hole = |i: usize| {
        let p = rings[i].points[0];
        let depth =
            (0..rings.len()).filter(|&j| j != i && boxes[j].contains(p) && point_in_ring(&rings[j].points, p)).count();
        depth % 2 == 1
    };
    let holes: Vec<bool> = (0..rings.len()).map(is_hole).collect();
    Ok(rings
        .into_iter()
        .zip(loops)
        .zip(holes)
        .map(
            |((ring, segs), hole)| {
                if hole { Ring::flatten(&segs.iter().rev().map(Seg::reversed).collect::<Vec<_>>()) } else { ring }
            },
        )
        .collect())
}

/// 구멍을 뺀 단면을 삼각분할한다. 결과는 모든 윤곽 점을 이어 붙인 번호의 반시계 삼각형이다.
///
/// 벽과 빈틈없이 맞물리려면 입력 정점과 변이 결과에 그대로 남아야 한다. lyon은 y좌표가 같은 정점이
/// 많을 때 T-접합을 만들어 이 조건을 깨므로 구속 들로네 분할을 쓴다.
fn triangulate(rings: &[Ring]) -> Result<Vec<[u32; 3]>> {
    let failed = || CadError::profile("단면을 삼각분할할 수 없습니다");
    let (mut vertices, mut constraints) = (vec![], vec![]);
    for r in rings {
        let base = vertices.len();
        vertices.extend(r.points.iter().map(|p| Point2::new(p.x, p.y)));
        constraints.extend((0..r.len()).map(|i| [base + i, base + (i + 1) % r.len()]));
    }
    let count = vertices.len();
    let mut conflict = false;
    let cdt = ConstrainedDelaunayTriangulation::<Point2<f64>>::try_bulk_load_cdt(vertices, constraints, |_| {
        conflict = true;
    })
    .map_err(|_| failed())?;
    if conflict || cdt.num_vertices() != count {
        return Err(failed());
    }
    // 바깥 면에서 시작해 구속 변을 넘을 때마다 안팎을 뒤집는다(짝홀 규칙).
    let mut inside: Vec<Option<bool>> = vec![None; cdt.num_all_faces()];
    let outer = cdt.outer_face();
    inside[outer.index()] = Some(false);
    let mut queue: Vec<_> = cdt.convex_hull().map(|e| (e, false)).collect();
    // 볼록 껍질 변은 바깥 면에 속하므로 반대쪽 면으로 넘어간다.
    while let Some((edge, from)) = queue.pop() {
        let state = from != edge.is_constraint_edge();
        let Some(face) = edge.rev().face().as_inner() else { continue };
        let slot = &mut inside[face.index()];
        if slot.is_none() {
            *slot = Some(state);
            queue.extend(face.adjacent_edges().map(|e| (e, state)));
        }
    }
    Ok(cdt
        .inner_faces()
        .filter(|f| inside[f.index()] == Some(true))
        .map(|f| f.vertices().map(|v| v.index() as u32))
        .collect())
}

/// 닫힌 윤곽들을 짝홀 규칙으로 `height`(mm)만큼 +Z로 돌출한다.
pub fn extrude_loops(loops: Vec<Vec<Seg>>, height: f64) -> Result<Mesh> {
    measured_loops(loops, height).map(|(mesh, _)| mesh)
}

/// 메시와, 수밀 검사에서 이미 구한 체적(mm³).
fn measured_loops(loops: Vec<Vec<Seg>>, height: f64) -> Result<(Mesh, f64)> {
    if !(height.is_finite() && height > 0.0) {
        return Err(CadError::profile("돌출 높이는 양수여야 합니다"));
    }
    let rings = build_rings(loops)?;
    let points: Vec<Vec2> = rings.iter().flat_map(|r| r.points.iter().copied()).collect();
    let cap = triangulate(&rings)?;

    let mut mesh = Mesh::default();
    for (z, normal) in [(height, Vec3::Z), (0.0, Vec3::NEG_Z)] {
        let base = mesh.positions.len() as u32;
        mesh.positions.extend(points.iter().map(|p| p.extend(z)));
        mesh.normals.extend(std::iter::repeat_n(normal, points.len()));
        for &[a, b, c] in &cap {
            let t = if normal.z > 0.0 { [a, b, c] } else { [a, c, b] };
            mesh.indices.extend(t.map(|i| i + base));
        }
    }
    mesh.top_cap = 0..cap.len() * 3;
    for ring in &rings {
        for i in 0..ring.len() {
            let (a, b) = ring.edge(i);
            let base = mesh.positions.len() as u32;
            mesh.positions.extend([a.extend(0.0), b.extend(0.0), b.extend(height), a.extend(height)]);
            let [na, nb] = ring.normals[i].map(|n| n.extend(0.0).as_vec3());
            mesh.normals.extend([na, nb, nb, na]);
            mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
            mesh.edges.push([a.extend(0.0), b.extend(0.0)]);
            mesh.edges.push([a.extend(height), b.extend(height)]);
            if ring.sharp[i] {
                mesh.edges.push([a.extend(0.0), a.extend(height)]);
            }
        }
    }
    if !mesh.is_watertight() {
        return Err(CadError::profile("단면에서 수밀 메시를 만들 수 없습니다"));
    }
    // 삼각분할이 단면 전체를 정확히 덮는지 확인한다.
    let area: f64 = rings
        .iter()
        .map(|r| {
            let mut p = r.points.clone();
            p.push(p[0]);
            signed_area(&p)
        })
        .sum();
    let volume = mesh.volume();
    if (volume - area * height).abs() > 1e-6 * (area * height).abs() {
        return Err(CadError::profile("돌출 부피가 단면적과 일치하지 않습니다"));
    }
    Ok((mesh, volume))
}

/// 문서의 현재 높이로 단면을 돌출한다.
pub fn extrude_document(doc: &Document, only: Option<&[EntityId]>) -> Result<Mesh> {
    measured_document(doc, only).map(|(mesh, _)| mesh)
}

/// [`extrude_document`]의 메시와 체적(mm³). 체적을 다시 합산하지 않아도 된다.
pub fn measured_document(doc: &Document, only: Option<&[EntityId]>) -> Result<(Mesh, f64)> {
    measured_loops(profile_loops(doc, only)?, doc.height_mm())
}
