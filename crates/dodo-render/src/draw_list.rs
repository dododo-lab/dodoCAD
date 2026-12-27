//! CPU에서 만드는 2D 그리기 목록. 모든 좌표는 좌상단 원점 픽셀이다.

use crate::color::Rgba;
use crate::font::FontAtlas;
use bytemuck::{Pod, Zeroable};
use dodo_core::Vec2;
use std::mem::take;
use std::ops::Range;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct SegmentInstance {
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub color: Rgba,
    pub width_px: f32,
    pub selected: u32,
    pub miter_a: [f32; 2],
    pub miter_b: [f32; 2],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct TriVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: Rgba,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DrawCmd {
    Segments(Range<u32>),
    Triangles(Range<u32>),
}

#[derive(Debug, Clone, Copy)]
pub struct Stroke<'a> {
    pub width: f64,
    pub color: Rgba,
    pub selected: bool,
    /// 켜짐/꺼짐이 번갈아 나오는 화면 길이.
    pub dash: &'a [f64],
}

impl Stroke<'static> {
    pub fn solid(width: f64, color: Rgba) -> Self {
        Self { width, color, selected: false, dash: &[] }
    }
}

const MITER_LIMIT: f64 = 4.0;
const SOLID_UV: [f32; 2] = [-1.0, -1.0];

pub struct DrawList {
    pub segments: Vec<SegmentInstance>,
    pub triangles: Vec<TriVertex>,
    pub commands: Vec<DrawCmd>,
    /// 화면 밖 선분을 버리고 거대한 좌표를 자르는 영역.
    clip_min: Vec2,
    clip_max: Vec2,
    /// 호출마다 비우고 용량만 재사용하는 작업 버퍼. 쓰는 동안 [`std::mem::take`]로 꺼내므로 중첩해서 불러도
    /// 서로 덮어쓰지 않고, 끝나면 반드시 되돌려 놓는다.
    scratch_pts: Vec<Vec2>,
    scratch_run: Vec<Vec2>,
    scratch_normals: Vec<Vec2>,
    scratch_tris: Vec<TriVertex>,
}

fn f(v: Vec2) -> [f32; 2] {
    v.as_vec2().to_array()
}
fn normal(d: Vec2) -> Vec2 {
    Vec2::new(-d.y, d.x)
}

impl DrawList {
    pub fn new(viewport: Vec2) -> Self {
        let margin = Vec2::splat(64.0);
        Self {
            segments: vec![],
            triangles: vec![],
            commands: vec![],
            clip_min: -margin,
            clip_max: viewport + margin,
            scratch_pts: vec![],
            scratch_run: vec![],
            scratch_normals: vec![],
            scratch_tris: vec![],
        }
    }

    fn push_segment(&mut self, s: SegmentInstance) {
        self.segments.push(s);
        let n = self.segments.len() as u32;
        match self.commands.last_mut() {
            Some(DrawCmd::Segments(r)) => r.end = n,
            _ => self.commands.push(DrawCmd::Segments(n - 1..n)),
        }
    }

    fn push_triangles(&mut self, v: &[TriVertex]) {
        if v.is_empty() {
            return;
        }
        let start = self.triangles.len() as u32;
        self.triangles.extend_from_slice(v);
        let end = self.triangles.len() as u32;
        match self.commands.last_mut() {
            Some(DrawCmd::Triangles(r)) => r.end = end,
            _ => self.commands.push(DrawCmd::Triangles(start..end)),
        }
    }

    pub fn fill(&mut self, points: &[Vec2], color: Rgba) {
        let mut v = take(&mut self.scratch_tris);
        v.clear();
        v.extend(points.iter().map(|&p| TriVertex { pos: f(p), uv: SOLID_UV, color }));
        self.push_triangles(&v);
        self.scratch_tris = v;
    }

    pub fn fill_rect(&mut self, a: Vec2, b: Vec2, color: Rgba) {
        let (c, d) = (Vec2::new(b.x, a.y), Vec2::new(a.x, b.y));
        self.fill(&[a, c, b, a, b, d], color);
    }

    pub fn line(&mut self, a: Vec2, b: Vec2, stroke: Stroke) {
        self.stroke(&[a, b], false, stroke);
    }

    /// Liang–Barsky. 보이는 매개변수 구간을 돌려준다.
    fn visible(&self, a: Vec2, b: Vec2) -> Option<(f64, f64)> {
        let d = b - a;
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        for (p, q) in [
            (-d.x, a.x - self.clip_min.x),
            (d.x, self.clip_max.x - a.x),
            (-d.y, a.y - self.clip_min.y),
            (d.y, self.clip_max.y - a.y),
        ] {
            if p == 0.0 {
                if q < 0.0 {
                    return None;
                }
            } else if p < 0.0 {
                t0 = t0.max(q / p);
            } else {
                t1 = t1.min(q / p);
            }
        }
        (t0 < t1).then_some((t0, t1))
    }

    pub fn stroke(&mut self, points: &[Vec2], closed: bool, stroke: Stroke) {
        let mut p = take(&mut self.scratch_pts);
        p.clear();
        self.stroke_distinct(&mut p, points, closed, stroke);
        self.scratch_pts = p;
    }

    /// `p`에 겹친 점을 뺀 경로를 만들어 긋는다.
    fn stroke_distinct(&mut self, p: &mut Vec<Vec2>, points: &[Vec2], closed: bool, stroke: Stroke) {
        for &q in points {
            if p.last().is_none_or(|l| l.distance_squared(q) > 1e-6) {
                p.push(q);
            }
        }
        if closed && p.len() > 1 && p[0].distance_squared(p[p.len() - 1]) <= 1e-6 {
            p.pop();
        }
        if p.len() < 2 {
            return;
        }
        if stroke.dash.is_empty() {
            self.solid(p, closed && p.len() > 2, stroke);
        } else {
            if closed {
                p.push(p[0]);
            }
            self.dashed(p, stroke);
        }
    }

    fn solid(&mut self, p: &[Vec2], closed: bool, s: Stroke) {
        if let ([a, b], false) = (p, closed) {
            return self.single(*a, *b, s);
        }
        let mut normals = take(&mut self.scratch_normals);
        normals.clear();
        self.joined(&mut normals, p, closed, s);
        self.scratch_normals = normals;
    }

    /// 이음이 없는 선분 하나. 양끝이 모두 자기 법선이라 miter를 계산하지 않는다.
    fn single(&mut self, a: Vec2, b: Vec2, s: Stroke) {
        let Some((t0, t1)) = self.visible(a, b) else { return };
        let own = f(normal((b - a).normalize()));
        self.push_segment(SegmentInstance {
            a: f(a.lerp(b, t0)),
            b: f(a.lerp(b, t1)),
            color: s.color,
            width_px: s.width as f32,
            selected: u32::from(s.selected),
            miter_a: own,
            miter_b: own,
        });
    }

    /// 세 점 이상이거나 닫힌 경로. `normals`는 비어 있는 작업 버퍼다.
    fn joined(&mut self, normals: &mut Vec<Vec2>, p: &[Vec2], closed: bool, s: Stroke) {
        let n = p.len();
        let count = if closed { n } else { n - 1 };
        normals.extend((0..count).map(|i| normal((p[(i + 1) % n] - p[i]).normalize())));
        // 정점 i에서 만나는 두 변의 miter. 한계를 넘으면 직각 끝 + bevel 삼각형으로 바꾼다.
        let miter = |i: usize| -> Option<Vec2> {
            let (before, after) = match (closed, i) {
                (true, _) => (normals[(i + count - 1) % count], normals[i % count]),
                (false, i) if i == 0 || i == n - 1 => return None,
                (false, i) => (normals[i - 1], normals[i]),
            };
            let m = before + after;
            let scale = 2.0 / m.length_squared();
            (m.length() * scale <= MITER_LIMIT).then(|| m * scale)
        };
        for i in 0..count {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let Some((t0, t1)) = self.visible(a, b) else { continue };
            let j = (i + 1) % n;
            let own = normals[i];
            let ma = if t0 == 0.0 { miter(i).unwrap_or(own) } else { own };
            let end_miter = miter(j);
            let mb = if t1 == 1.0 { end_miter.unwrap_or(own) } else { own };
            self.push_segment(SegmentInstance {
                a: f(a.lerp(b, t0)),
                b: f(a.lerp(b, t1)),
                color: s.color,
                width_px: s.width as f32,
                selected: u32::from(s.selected),
                miter_a: f(ma),
                miter_b: f(mb),
            });
            if t1 == 1.0 && end_miter.is_none() && (closed || j != n - 1) {
                let next = normals[j % count];
                let d = b - a;
                let turn = d.x * (p[(j + 1) % n] - b).y - d.y * (p[(j + 1) % n] - b).x;
                let k = if turn > 0.0 { -0.5 } else { 0.5 } * s.width;
                self.fill(&[b, b + own * k, b + next * k], s.color);
            }
        }
    }

    /// 누적 화면 길이로 위상을 잡으므로 정점을 지나도 점선이 끊기지 않는다.
    fn dashed(&mut self, p: &[Vec2], s: Stroke) {
        let period: f64 = s.dash.iter().sum();
        let solid = Stroke { dash: &[], ..s };
        let mut travelled = 0.0;
        let mut run = take(&mut self.scratch_run);
        run.clear();
        for w in p.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len = a.distance(b);
            let Some((t0, t1)) = self.visible(a, b) else {
                self.flush(&mut run, solid);
                travelled += len;
                continue;
            };
            if t0 > 0.0 {
                self.flush(&mut run, solid);
            }
            let at = |d: f64| a.lerp(b, d / len);
            let (mut d, end) = (t0 * len, t1 * len);
            while d < end {
                let mut phase = (travelled + d).rem_euclid(period);
                let mut k = 0;
                while k + 1 < s.dash.len() && phase >= s.dash[k] {
                    phase -= s.dash[k];
                    k += 1;
                }
                let next = (d + (s.dash[k] - phase).max(1e-3)).min(end);
                if k % 2 == 0 {
                    if run.is_empty() {
                        run.push(at(d));
                    }
                    run.push(at(next));
                } else {
                    self.flush(&mut run, solid);
                }
                d = next;
            }
            if t1 < 1.0 {
                self.flush(&mut run, solid);
            }
            travelled += len;
        }
        self.flush(&mut run, solid);
        self.scratch_run = run;
    }

    fn flush(&mut self, run: &mut Vec<Vec2>, s: Stroke) {
        if run.len() > 1 {
            self.solid(run, false, s);
        }
        run.clear();
    }

    /// `origin`은 기준선 왼쪽 끝, `dir`은 글자 진행 방향(단위 벡터)이다.
    pub fn text(&mut self, atlas: &mut FontAtlas, text: &str, origin: Vec2, dir: Vec2, size: f64, color: Rgba) {
        self.text_scaled(atlas, text, origin, dir, size, 1.0, color);
    }

    /// 수평 폭 배율(`x_scale`)을 적용해 문자를 그린다. AutoCAD 도면 표/표제란 자폭과 맞추는 데 쓴다.
    #[allow(clippy::too_many_arguments)]
    pub fn text_scaled(
        &mut self,
        atlas: &mut FontAtlas,
        text: &str,
        origin: Vec2,
        dir: Vec2,
        size: f64,
        x_scale: f64,
        color: Rgba,
    ) {
        let down = normal(dir);
        let mut out = take(&mut self.scratch_tris);
        out.clear();
        atlas.layout(text, size as f32, |q| {
            let corner = |x: usize, y: usize| {
                let px = [q.min[0], q.max[0]][x];
                let py = [q.min[1], q.max[1]][y];
                TriVertex {
                    pos: f(origin + dir * (f64::from(px) * x_scale) + down * f64::from(py)),
                    uv: [[q.uv_min[0], q.uv_max[0]][x], [q.uv_min[1], q.uv_max[1]][y]],
                    color,
                }
            };
            out.extend([corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 0), corner(1, 1), corner(0, 1)]);
        });
        self.push_triangles(&out);
        self.scratch_tris = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }
    const WHITE: Rgba = [1.0; 4];

    #[test]
    fn dash_phase_continues_across_vertices() {
        let mut l = DrawList::new(v(1000.0, 1000.0));
        let dash = Stroke { dash: &[6.0, 4.0], ..Stroke::solid(1.0, WHITE) };
        l.stroke(&[v(0.0, 0.0), v(3.0, 0.0), v(3.0, 20.0)], false, dash);
        // 첫 점선(6px)은 모서리에서 3+3으로 이어지고 다음 점선은 누적 10px에서 시작한다.
        assert_eq!(l.segments[0].b, [3.0, 0.0]);
        assert_eq!((l.segments[1].a, l.segments[1].b), ([3.0, 0.0], [3.0, 3.0]));
        assert_eq!(l.segments[2].a, [3.0, 7.0]);
    }

    #[test]
    fn huge_geometry_is_clipped() {
        let mut l = DrawList::new(v(1000.0, 800.0));
        let dash = Stroke { dash: &[12.0, 4.0, 2.0, 4.0], ..Stroke::solid(1.0, WHITE) };
        l.line(v(-1e9, 400.0), v(1e9, 400.0), dash);
        assert!(l.segments.len() < 200);
        l.line(v(-1e9, -500.0), v(1e9, -500.0), Stroke::solid(1.0, WHITE));
        assert!(l.segments.iter().all(|s| s.a[0] >= -64.5 && s.b[0] <= 1064.5 && s.a[1] == 400.0));
    }

    #[test]
    fn joints_share_miter_and_respect_limit() {
        let mut l = DrawList::new(v(100.0, 100.0));
        l.stroke(&[v(0.0, 0.0), v(50.0, 0.0), v(50.0, 50.0)], false, Stroke::solid(2.0, WHITE));
        assert_eq!(l.segments[0].miter_b, l.segments[1].miter_a);
        assert!((l.segments[0].miter_b[0].hypot(l.segments[0].miter_b[1]) - 2f32.sqrt()).abs() < 1e-6);
        l.stroke(&[v(0.0, 0.0), v(50.0, 0.0), v(0.0, 2.0)], false, Stroke::solid(2.0, WHITE));
        assert_eq!(l.triangles.len(), 3, "예각은 bevel로 채운다");
    }

    /// 두 점 전용 경로가 이음을 계산하는 일반 경로와 같은 인스턴스를 만드는지.
    #[test]
    fn two_point_strokes_match_the_general_path() {
        let same = |a: &DrawList, b: &DrawList| {
            assert_eq!(bytemuck::cast_slice::<_, u8>(&a.segments), bytemuck::cast_slice::<_, u8>(&b.segments));
            assert_eq!((&a.commands, a.triangles.len()), (&b.commands, b.triangles.len()));
        };
        for (a, b) in [
            (v(10.0, 10.0), v(60.0, 35.0)),
            (v(90.0, 5.0), v(90.0, 80.0)),
            // 한쪽 또는 양쪽이 잘리거나 완전히 벗어난 선.
            (v(-900.0, 20.0), v(50.0, 70.0)),
            (v(-1e9, 40.0), v(1e9, 41.0)),
            (v(-900.0, -900.0), v(900.0, -901.0)),
        ] {
            for selected in [false, true] {
                let stroke = Stroke { selected, ..Stroke::solid(2.5, WHITE) };
                let (mut fast, mut general) = (DrawList::new(v(100.0, 100.0)), DrawList::new(v(100.0, 100.0)));
                // 겹친 점은 빼고 센다.
                fast.stroke(&[a, a, b, b], false, stroke);
                general.joined(&mut vec![], &[a, b], false, stroke);
                same(&fast, &general);
            }
        }
        let mut l = DrawList::new(v(100.0, 100.0));
        l.line(v(5.0, 5.0), v(5.0, 5.0), Stroke::solid(1.0, WHITE));
        l.stroke(&[], true, Stroke::solid(1.0, WHITE));
        assert!(l.segments.is_empty() && l.commands.is_empty(), "길이가 0이면 그리지 않는다");
    }

    #[test]
    fn two_point_dashes_keep_phase() {
        let mut l = DrawList::new(v(100.0, 100.0));
        l.line(v(0.0, 50.0), v(25.0, 50.0), Stroke { dash: &[7.0, 4.0], ..Stroke::solid(2.0, WHITE) });
        let runs: Vec<_> = l.segments.iter().map(|s| (s.a[0], s.b[0])).collect();
        assert_eq!(runs, [(0.0, 7.0), (11.0, 18.0), (22.0, 25.0)]);
    }

    /// 앞선 호출의 내용이 새지 않고, 조기에 끝나거나 bevel로 중첩해 불러도 용량을 되돌려 받는다.
    #[test]
    fn scratch_buffers_are_reused_without_leaking() {
        let draw = |l: &mut DrawList| {
            let solid = Stroke::solid(2.0, WHITE);
            l.stroke(&[v(0.0, 0.0), v(50.0, 0.0), v(0.0, 2.0)], false, solid);
            l.stroke(&[v(1.0, 1.0)], false, solid);
            l.stroke(&[v(9.0, 9.0), v(40.0, 9.0), v(40.0, 40.0)], true, Stroke { dash: &[6.0, 4.0], ..solid });
            l.fill(&[], WHITE);
            l.fill_rect(v(1.0, 1.0), v(3.0, 3.0), WHITE);
        };
        let mut once = DrawList::new(v(100.0, 100.0));
        draw(&mut once);
        let mut twice = DrawList::new(v(100.0, 100.0));
        draw(&mut twice);
        let capacity = |l: &DrawList| {
            [
                l.scratch_pts.capacity(),
                l.scratch_run.capacity(),
                l.scratch_normals.capacity(),
                l.scratch_tris.capacity(),
            ]
        };
        let warm = capacity(&twice);
        assert!(warm.iter().all(|c| *c > 0), "{warm:?}");
        let (segments, triangles) = (twice.segments.len(), twice.triangles.len());
        draw(&mut twice);
        assert_eq!(capacity(&twice), warm, "다시 그려도 늘지 않는다");
        assert_eq!(
            bytemuck::cast_slice::<_, u8>(&twice.segments[segments..]),
            bytemuck::cast_slice::<_, u8>(&once.segments)
        );
        assert_eq!(
            bytemuck::cast_slice::<_, u8>(&twice.triangles[triangles..]),
            bytemuck::cast_slice::<_, u8>(&once.triangles)
        );
    }
}
