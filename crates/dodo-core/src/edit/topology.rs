//! 분해와 결합. 선택 요약의 가능 여부와 실제 편집이 같은 계획을 쓴다.

use super::{editable, targets};
use crate::geom::{EPS, Seg};
use crate::{CadError, Document, Entity, EntityId, Geometry, PolyVertex, Result, Vec2};
use std::collections::HashMap;
use std::f64::consts::TAU;

/// 결합할 끝점을 같은 점으로 보는 거리(mm). 돌출 단면의 허용치와는 별개다.
pub const JOIN_TOLERANCE_MM: f64 = 1e-4;

const NOTHING_TO_EXPLODE: &str = "사각형이나 두 구간 이상인 폴리선을 선택하세요";
const NOTHING_TO_JOIN: &str = "끝점이 맞닿은 두 객체 이상을 선택하세요";
const AMBIGUOUS: &str = "끝점이 촘촘히 이어져 연결할 위치가 모호합니다. 끝점을 정리한 뒤 다시 시도하세요";

/// 원본 묶음을 대신할 형상. 레이어와 보조선 여부는 가장 작은 ID인 첫 원본을 따른다.
#[derive(Debug, Clone, PartialEq)]
pub struct Rebuild {
    /// 오름차순이며 비어 있지 않다.
    pub sources: Vec<EntityId>,
    pub geometry: Vec<Geometry>,
}

/// 모든 대상을 편집할 수 있는지 먼저 확인한다.
fn sources(doc: &Document, ids: &[EntityId]) -> Result<Vec<Entity>> {
    targets(ids.to_vec())?.into_iter().map(|id| editable(doc, id).cloned()).collect()
}

/// 사각형과 폴리선을 구간마다 독립된 선·호로 나눈다. 나눌 수 없는 형상은 계획에 넣지 않는다.
pub fn plan_explode(doc: &Document, ids: &[EntityId]) -> Result<Vec<Rebuild>> {
    let mut plan = vec![];
    for e in sources(doc, ids)? {
        let segs = match &e.geometry {
            Geometry::Rectangle { .. } => e.geometry.segments(),
            Geometry::Polyline { closed, .. } => {
                let segs = e.geometry.segments();
                if !closed && segs.len() < 2 {
                    continue;
                }
                segs
            }
            _ => continue,
        };
        let geometry = segs.iter().map(piece).collect::<Result<_>>()?;
        plan.push(Rebuild { sources: vec![e.id], geometry });
    }
    if plan.is_empty() { Err(CadError::geometry(NOTHING_TO_EXPLODE)) } else { Ok(plan) }
}

/// 조각 하나의 독립 형상. 반지름이 한계를 넘을 만큼 평평한 호는 직선과 구분되지 않으므로 선으로 만든다.
fn piece(seg: &Seg) -> Result<Geometry> {
    let g = Geometry::from_seg(seg);
    let Err(error) = g.validate() else { return Ok(g) };
    let (a, b) = (seg.start(), seg.end());
    let line = Geometry::Line { a, b };
    let flat = seg.bulge().abs() * a.distance(b) * 0.5 <= EPS;
    if flat && line.validate().is_ok() { Ok(line) } else { Err(error) }
}

/// 끝점이 맞닿은 열린 선·호·폴리선을 성분마다 가장 적은 수의 폴리선으로 잇는다.
///
/// 끝점만 비교하므로 중간에서 교차하는 형상은 이어지지 않는다. 혼자 떨어진 형상은 계획에 넣지 않는다.
pub fn plan_join(doc: &Document, ids: &[EntityId]) -> Result<Vec<Rebuild>> {
    let (ids, chains): (Vec<EntityId>, Vec<Vec<PolyVertex>>) =
        sources(doc, ids)?.iter().filter_map(|e| Some((e.id, chain(&e.geometry)?))).unzip();
    let ends: Vec<Vec2> = chains.iter().flat_map(|c| [c[0].point, c[c.len() - 1].point]).collect();
    let nodes = cluster(&ends)?;
    let edges: Vec<[usize; 2]> = nodes.as_chunks::<2>().0.to_vec();

    let mut plan = vec![];
    for members in components(&edges, ends.len()) {
        if members.len() < 2 {
            continue;
        }
        let geometry = trails(&edges, &members)
            .iter()
            .map(|trail| {
                let g = assemble(trail, &chains, &edges, &ends);
                check(&g).map(|()| g)
            })
            .collect::<Result<_>>()?;
        plan.push(Rebuild { sources: members.iter().map(|&i| ids[i]).collect(), geometry });
    }
    if plan.is_empty() { Err(CadError::geometry(NOTHING_TO_JOIN)) } else { Ok(plan) }
}

/// 이을 수 있는 형상의 정점열. 마지막 정점의 bulge는 쓰지 않으므로 0이다.
fn chain(g: &Geometry) -> Option<Vec<PolyVertex>> {
    match g {
        Geometry::Line { .. } => {}
        Geometry::Arc { sweep, .. } if *sweep < TAU => {}
        Geometry::Polyline { vertices, closed: false } => {
            let mut vertices = vertices.clone();
            vertices.last_mut()?.bulge = 0.0;
            return Some(vertices);
        }
        _ => return None,
    }
    match Geometry::from_path(&g.segments(), false) {
        Geometry::Polyline { vertices, .. } => Some(vertices),
        _ => None,
    }
}

/// 진행 방향을 뒤집는다. 구간마다 [`Seg::reversed`]를 적용한 것과 같으며 내부 정점은 계산을 거치지 않는다.
fn reversed(chain: &[PolyVertex]) -> Vec<PolyVertex> {
    let n = chain.len();
    (0..n)
        .rev()
        .map(|i| PolyVertex { point: chain[i].point, bulge: if i > 0 { -chain[i - 1].bulge } else { 0.0 } })
        .collect::<Vec<_>>()
}

/// 허용 거리 안인지. 큰 좌표의 반올림 때문에 정확히 허용 거리인 끝점을 놓치지 않는다.
fn touches(a: Vec2, b: Vec2) -> bool {
    let rounding = 4.0 * f64::EPSILON * a.abs().max(b.abs()).max_element();
    a.distance(b) <= JOIN_TOLERANCE_MM + rounding
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// 뿌리는 언제나 묶음에서 가장 작은 번호다.
fn union(parent: &mut [usize], a: usize, b: usize) {
    let (a, b) = (find(parent, a), find(parent, b));
    parent[a.max(b)] = a.min(b);
}

/// 점마다 대표점의 번호. 대표는 묶음의 첫 점이며, 연쇄로 허용 거리보다 멀리 끌려가는 점이 있으면 오류다.
fn cluster(points: &[Vec2]) -> Result<Vec<usize>> {
    // 반올림 여유를 더해도 이웃 칸 밖으로 나가지 않도록 칸을 허용 거리보다 넓게 잡는다.
    let cell = |v: f64| (v / (2.0 * JOIN_TOLERANCE_MM)).floor() as i64;
    let mut parent: Vec<usize> = (0..points.len()).collect();
    // 한 점에 많은 선이 모여도 서로 다른 좌표끼리만 비교한다.
    let mut exact: HashMap<[u64; 2], usize> = HashMap::with_capacity(points.len());
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::with_capacity(points.len());
    for (i, &p) in points.iter().enumerate() {
        let first = *exact.entry(p.to_array().map(|v| (v + 0.0).to_bits())).or_insert(i);
        if first != i {
            union(&mut parent, first, i);
            continue;
        }
        let (x, y) = (cell(p.x), cell(p.y));
        for dx in -1..=1 {
            for dy in -1..=1 {
                for &j in cells.get(&(x.saturating_add(dx), y.saturating_add(dy))).into_iter().flatten() {
                    if touches(points[j], p) {
                        union(&mut parent, j, i);
                    }
                }
            }
        }
        cells.entry((x, y)).or_default().push(i);
    }
    (0..points.len())
        .map(|i| {
            let root = find(&mut parent, i);
            if touches(points[root], points[i]) { Ok(root) } else { Err(CadError::geometry(AMBIGUOUS)) }
        })
        .collect()
}

/// 이어진 간선 묶음. 묶음과 그 안의 간선은 모두 번호 순이다.
fn components(edges: &[[usize; 2]], nodes: usize) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..nodes).collect();
    for &[a, b] in edges {
        union(&mut parent, a, b);
    }
    let mut slots: HashMap<usize, usize> = HashMap::new();
    let mut groups: Vec<Vec<usize>> = vec![];
    for (i, &[a, _]) in edges.iter().enumerate() {
        let slot = *slots.entry(find(&mut parent, a)).or_insert_with(|| {
            groups.push(vec![]);
            groups.len() - 1
        });
        groups[slot].push(i);
    }
    groups
}

/// 한 간선을 지나는 방향. `from`은 들어간 끝(0 = 시작, 1 = 끝)이다.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    edge: usize,
    from: usize,
}

/// 이어진 간선을 한 번씩만 지나는 최소 개수의 경로.
///
/// 홀수 차수 점을 둘씩 가상 간선으로 이어 한 순환을 만들고 가상 간선에서 자른다.
fn trails(edges: &[[usize; 2]], members: &[usize]) -> Vec<Vec<Step>> {
    let mut local: Vec<[usize; 2]> = members.iter().map(|&i| edges[i]).collect();
    let real = local.len();
    let mut degree: HashMap<usize, usize> = HashMap::new();
    for &n in local.iter().flatten() {
        *degree.entry(n).or_default() += 1;
    }
    let mut odd: Vec<usize> = degree.into_iter().filter(|(_, d)| d % 2 == 1).map(|(n, _)| n).collect();
    odd.sort_unstable();
    local.extend_from_slice(odd.as_chunks::<2>().0);

    let mut links: HashMap<usize, Vec<Step>> = HashMap::new();
    for (edge, ends) in local.iter().enumerate() {
        for from in [0, 1] {
            links.entry(ends[from]).or_default().push(Step { edge, from });
        }
    }
    // 아직 보지 않은 간선이 끝에 오도록 뒤집어 작은 번호부터 꺼낸다.
    links.values_mut().for_each(|l| l.reverse());
    let mut used = vec![false; local.len()];
    let mut circuit: Vec<Step> = Vec::with_capacity(local.len());
    let mut stack: Vec<(usize, Option<Step>)> = vec![(local[0][0], None)];
    while let Some(&(node, via)) = stack.last() {
        let next = loop {
            match links.get_mut(&node).and_then(Vec::pop) {
                Some(s) if used[s.edge] => {}
                other => break other,
            }
        };
        if let Some(s) = next {
            used[s.edge] = true;
            stack.push((local[s.edge][1 - s.from], Some(s)));
        } else {
            stack.pop();
            circuit.extend(via);
        }
    }
    circuit.reverse();
    debug_assert_eq!(circuit.len(), local.len(), "모든 간선을 한 번씩 지난다");

    let Some(cut) = circuit.iter().position(|s| s.edge >= real) else {
        return vec![circuit.iter().map(|s| Step { edge: members[s.edge], ..*s }).collect()];
    };
    circuit.rotate_left(cut + 1);
    circuit
        .split(|s| s.edge >= real)
        .filter(|t| !t.is_empty())
        .map(|t| t.iter().map(|s| Step { edge: members[s.edge], ..*s }).collect())
        .collect()
}

/// 경로를 폴리선으로 만든다. 이어지는 끝점만 대표점으로 옮기고 내부 정점과 bulge는 그대로 둔다.
fn assemble(trail: &[Step], chains: &[Vec<PolyVertex>], edges: &[[usize; 2]], points: &[Vec2]) -> Geometry {
    let mut vertices: Vec<PolyVertex> = vec![];
    for s in trail {
        let mut part = if s.from == 0 { chains[s.edge].clone() } else { reversed(&chains[s.edge]) };
        let [start, end] = [s.from, 1 - s.from].map(|k| edges[s.edge][k]);
        if start == end && part.len() == 2 && part[0].bulge != 0.0 {
            // 양 끝이 맞닿은 호 하나는 현이 없어 bulge로 나타낼 수 없으므로 반으로 나눈다.
            let arc = Seg::from_bulge(part[0].point, part[1].point, part[0].bulge);
            let half = arc.sub(0.0, 0.5);
            part[0].bulge = half.bulge();
            part.insert(1, PolyVertex { point: half.end(), bulge: half.bulge() });
        }
        part[0].point = points[start];
        part.pop();
        vertices.extend(part);
    }
    let (first, last) = (trail[0], trail[trail.len() - 1]);
    let (start, end) = (edges[first.edge][first.from], edges[last.edge][1 - last.from]);
    let closed = start == end;
    if !closed {
        vertices.push(PolyVertex { point: points[end], bulge: 0.0 });
    }
    Geometry::Polyline { vertices, closed }
}

/// 같은 길을 되돌아와 면적 없이 닫히는 결과까지 거절한다.
fn check(g: &Geometry) -> Result<()> {
    if let Geometry::Polyline { vertices, closed: true } = g {
        // 8자처럼 부호 있는 면적이 상쇄되는 유효한 고리는 허용한다.
        let overlaps = match vertices.as_slice() {
            [a, b] => (a.bulge + b.bulge).abs() <= 1e-12,
            [a, b, rest @ ..] if vertices.iter().all(|v| v.bulge == 0.0) => {
                let axis = b.point - a.point;
                rest.iter().all(|v| axis.perp_dot(v.point - a.point) == 0.0)
            }
            _ => false,
        };
        if overlaps {
            return Err(CadError::geometry("겹친 형상은 닫힌 폴리선으로 결합할 수 없습니다"));
        }
    }
    g.validate()
}
