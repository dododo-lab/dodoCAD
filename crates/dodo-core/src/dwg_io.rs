//! DWG 가져오기(R12~R2018+). 쓰기는 지원하지 않는다.
//!
//! 파일 해독은 순수 Rust 라이브러리 `acadrust`에 맡기고, 여기서는 모형 공간의 객체를 월드 mm 형상으로 옮긴다.
//! 곡선·문자·해치 경계의 처리는 DXF 가져오기와 같은 코드를 쓴다.

mod convert;

use crate::document::{LineType, default_layers};
use crate::dxf_io::aci_rgb;
use crate::json_io::MAX_INPUT_BYTES;
use crate::{CadError, Document, Entity, Geometry, Layer, Result, Vec2};
use acadrust::entities::EntityCommon;
use acadrust::io::read::{ReadOutcome, ReadStats};
use acadrust::objects::ObjectType;
use acadrust::tables::BlockRecord;
use acadrust::{CadDocument, Color, DwgReadOptions, DwgReader, DxfError, EntityType};
use glam::DAffine2;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Cursor;

/// 도면에 직접 놓인 INSERT를 1로 센 블록 중첩 한도. DXF와 같다.
const MAX_BLOCK_DEPTH: usize = 8;
/// 객체·블록 전개·정점을 합친 작업량의 상한.
const MAX_WORK: usize = 1_000_000;
/// 압축을 푼 데이터의 상한. 작은 파일이 메모리를 소진하지 못하게 한다.
const MAX_DECOMPRESSED_BYTES: usize = 512 * 1024 * 1024;
/// 객체별 색·선종을 살리려고 추가하는 레이어 수의 상한.
const MAX_STYLE_LAYERS: usize = 128;

const READ_FAILED: &str = "DWG를 읽지 못했습니다. 파일 상태를 확인하세요.";

fn error(message: impl Into<String>) -> CadError {
    CadError::Dwg(message.into())
}

/// DWG 후보인지 본다. 실제 버전과 손상 여부는 [`import`]가 판정한다.
pub fn is_dwg(data: &[u8]) -> bool {
    data.len() >= 6 && data.starts_with(b"AC10")
}

/// DWG를 새 문서로 읽는다. 실패하면 호출자의 문서에는 아무 영향이 없다.
pub fn import(data: &[u8], name: &str) -> Result<(Document, Vec<String>)> {
    if data.is_empty() {
        return Err(error("파일이 비어 있습니다."));
    }
    if data.len() > MAX_INPUT_BYTES {
        return Err(error("128 MiB 이하 파일을 선택하세요."));
    }
    if !is_dwg(data) {
        return Err(error("DWG 파일이 아닙니다."));
    }
    if !matches!(&data[4..6], b"09" | b"12" | b"14" | b"15" | b"18" | b"21" | b"24" | b"27" | b"32") {
        return Err(error("지원하지 않는 DWG 버전입니다."));
    }
    // 해독기의 결함으로 일어난 패닉도 오류로 바꾼다. 문서는 끝까지 성공했을 때만 돌려준다.
    let work = || {
        let ReadOutcome { document, stats } = read(data)?;
        convert(&document, stats.skipped_source_records, name)
    };
    std::panic::catch_unwind(work).unwrap_or_else(|_| Err(error(READ_FAILED)))
}

fn read(data: &[u8]) -> Result<ReadOutcome> {
    let options =
        DwgReadOptions::failsafe().with_max_decompressed_bytes(MAX_DECOMPRESSED_BYTES).without_roundtrip_data();
    let mut reader = DwgReader::from_stream_with_options(Cursor::new(data), options);
    let first = reader.read_with_stats();
    match first {
        Ok(outcome) if outcome.stats.has_usable_drawing_data() => return Ok(outcome),
        Ok(outcome) if is_locked(&outcome.stats) => return Err(encrypted()),
        Err(e) if is_final(&e) => return Err(describe(e)),
        _ => {}
    }
    let recovered = reader.recover().map_err(describe)?;
    Ok(ReadOutcome { document: recovered.document, stats: recovered.stats })
}

/// 암호 구역이 있고 객체를 읽지 못했는지. 객체를 읽었다면 도면 정보만 암호화된 파일이다.
fn is_locked(stats: &ReadStats) -> bool {
    !stats.has_usable_drawing_data() && stats.diagnostics.iter().any(|d| d.code == "decryption-failed")
}

fn encrypted() -> CadError {
    error("암호화된 DWG는 열 수 없습니다. 암호를 해제한 사본을 선택하세요.")
}

fn is_final(e: &DxfError) -> bool {
    matches!(e, DxfError::Decryption(_) | DxfError::UnsupportedVersion(_))
}

fn describe(e: DxfError) -> CadError {
    match e {
        DxfError::Decryption(_) => encrypted(),
        DxfError::UnsupportedVersion(_) => error("지원하지 않는 DWG 버전입니다."),
        _ => error(READ_FAILED),
    }
}

/// `INSUNITS` 값의 mm 환산. DXF 가져오기와 같은 단위를 지원한다.
fn unit_scale(code: i16) -> Option<f64> {
    Some(match code {
        1 => 25.4,
        2 => 304.8,
        4 => 1.0,
        5 => 10.0,
        6 => 1e3,
        7 => 1e6,
        9 => 0.0254,
        10 => 914.4,
        13 => 1e-3,
        14 => 100.0,
        _ => return None,
    })
}

/// 블록이 직접 소유한 객체. 배치마다 있는 뷰포트와 블록의 시작·끝 표시는 내용으로 치지 않는다.
fn contents<'a>(doc: &'a CadDocument, block: &'a BlockRecord) -> Vec<&'a EntityType> {
    let structural = |e: &EntityType| {
        matches!(e, EntityType::Viewport(_) | EntityType::Block(_) | EntityType::BlockEnd(_) | EntityType::Seqend(_))
    };
    let mut seen = HashSet::new();
    let handles = block.entity_handles.iter().filter(|h| seen.insert(h.value()));
    handles.filter_map(|h| doc.get_entity(*h)).filter(|e| !structural(e)).collect()
}

/// 내용이 있는 첫 배치 공간. 배치 탭의 순서를 따른다.
fn first_paper_space(doc: &CadDocument) -> Option<Vec<&EntityType>> {
    let tabs: HashMap<u64, i16> = doc
        .objects
        .values()
        .filter_map(|o| match o {
            ObjectType::Layout(l) => Some((l.block_record.value(), l.tab_order)),
            _ => None,
        })
        .collect();
    let mut papers: Vec<_> = doc.block_records.iter().filter(|b| b.is_paper_space()).collect();
    papers.sort_by_key(|b| (tabs.get(&b.handle.value()).copied().unwrap_or(i16::MAX), b.handle.value()));
    papers.into_iter().map(|b| contents(doc, b)).find(|c| !c.is_empty())
}

fn convert(doc: &CadDocument, damaged: usize, name: &str) -> Result<(Document, Vec<String>)> {
    let mut importer = Importer::new(doc);
    let model = doc.block_records.iter().find(|b| b.is_model_space());
    let mut space = model.map(|b| contents(doc, b)).unwrap_or_default();
    if space.is_empty()
        && let Some(paper) = first_paper_space(doc)
    {
        importer.count(Note::PaperSpace);
        space = paper;
    }
    if space.is_empty() && damaged > 0 {
        // 빈 도면이 아니라 객체를 해독하지 못한 파일일 수 있다.
        return Err(error(READ_FAILED));
    }
    let units = doc.header.insertion_units;
    let scale = unit_scale(units).unwrap_or_else(|| {
        importer.count(if units == 0 { Note::Unitless } else { Note::UnknownUnit(units) });
        1.0
    });
    let units = DAffine2::from_scale(Vec2::splat(scale));
    for e in &space {
        importer.add(e, &units, None)?;
    }
    if !space.is_empty() && importer.entities.is_empty() {
        return Err(error("표시할 수 있는 객체가 없습니다."));
    }
    if damaged > 0 {
        *importer.notes.entry(Note::Damaged).or_default() += damaged;
    }
    let warnings = importer.warnings();
    let Importer { layers, entities, .. } = importer;
    // 모든 파일에 있는 "0"은 쓰지 않으면 옮기지 않는다.
    let used: HashSet<u64> = entities.iter().map(|e| e.layer).collect();
    let mut layers: Vec<Layer> =
        layers.into_iter().map(|l| l.layer).filter(|l| l.name != "0" || used.contains(&l.id)).collect();
    if layers.is_empty() {
        layers = default_layers();
    }
    let active = layers.iter().find(|l| l.visible && !l.locked).map(|l| l.id);
    let next = entities.len() as u64 + 1;
    let mut out = Document::from_parts(name.into(), Default::default(), layers, active, 18.0, next, entities)
        .map_err(|e| error(e.to_string()))?;
    out.camera = out.fit_camera(Vec2::new(1080.0, 1080.0), 80.0);
    Ok((out, warnings))
}

/// 옮기며 잃거나 바꾼 것의 종류. 선언 순서가 경고 순서다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Note {
    Unsupported(&'static str),
    Damaged,
    PaperSpace,
    Unitless,
    UnknownUnit(i16),
    Cycle,
    Depth,
    MissingBlock,
    ExternalReference,
    /// 근사하거나 투영한 객체 전체. 아래 둘은 그 내역이며 한 객체가 양쪽에 들 수 있다.
    Converted,
    Curve,
    Flattened,
    Fill,
    HatchBoundary,
    Dimension,
    StyleLayer,
    StyleLost,
    LineTypeLost,
    Hidden,
    Invalid,
}

/// 원본 레이어 하나, 또는 객체별 색·선종 때문에 갈라져 나온 레이어.
struct ImportedLayer {
    layer: Layer,
    frozen: bool,
}

/// 레이어·블록 상속을 풀어낸 객체의 표시 속성.
#[derive(Debug, Clone, Copy)]
struct Style {
    /// `Importer::layers`의 원본 레이어 위치.
    layer: usize,
    color: [u8; 3],
    line_type: LineType,
    /// 치수 표시 블록의 내용인지.
    dimension: bool,
}

/// 변환된 형상과 함께 전하는 부가 정보.
#[derive(Debug, Clone, Copy, Default)]
struct Traits {
    /// 곡선을 선분으로 근사했다.
    curve: bool,
    /// Z 좌표나 기울기를 잃었다.
    flattened: bool,
    construction: bool,
}

struct Importer<'a> {
    doc: &'a CadDocument,
    layers: Vec<ImportedLayer>,
    by_name: HashMap<String, usize>,
    by_style: HashMap<(usize, [u8; 3], &'static str), u64>,
    entities: Vec<Entity>,
    notes: BTreeMap<Note, usize>,
    work: usize,
    /// 전개 중인 블록의 핸들. 길이가 현재 깊이다.
    path: Vec<u64>,
}

/// 선종 이름을 커널의 세 종류로 묶는다. 실선이 아닌데 실선으로 바뀌면 두 번째 값이 참이다.
fn line_type(name: &str) -> (LineType, bool) {
    match name.to_uppercase().as_str() {
        t if t.starts_with("CENTER")
            || t.starts_with("PHANTOM")
            || t.starts_with("BORDER")
            || t.starts_with("DIVIDE")
            || t.starts_with("DASHDOT")
            || t.starts_with("ACAD_ISO04")
            || t.starts_with("ACAD_ISO08")
            || t.starts_with("ACAD_ISO10")
            || t.starts_with("ACAD_ISO12") =>
        {
            (LineType::Center, false)
        }
        t if t.starts_with("HIDDEN")
            || t.starts_with("DASHED")
            || t.starts_with("DOT")
            || t.starts_with("ACAD_ISO02")
            || t.starts_with("ACAD_ISO03")
            || t.starts_with("ACAD_ISO07") =>
        {
            (LineType::Hidden, false)
        }
        "" | "CONTINUOUS" | "BYLAYER" | "BYBLOCK" => (LineType::Continuous, false),
        _ => (LineType::Continuous, true),
    }
}

fn line_type_label(t: LineType) -> &'static str {
    match t {
        LineType::Continuous => "실선",
        LineType::Center => "중심선",
        LineType::Hidden => "숨은선",
    }
}

/// 어두운 CAD 배경(`#0F141B`)에서 보이지 않는 순검정(`#000000`)을 밝은 회백색으로 보정한다.
fn ensure_visible(rgb: [u8; 3]) -> [u8; 3] {
    if rgb == [0, 0, 0] { [220, 232, 246] } else { rgb }
}

fn color(c: Color) -> Option<[u8; 3]> {
    match c {
        Color::Rgb { r, g, b } => Some(ensure_visible([r, g, b])),
        Color::Index(i) => Some(aci_rgb(i)),
        Color::ByLayer | Color::ByBlock | Color::None => None,
    }
}

/// 블록 레코드를 찾는다. 정확 일치가 없으면 대소문자를 무시해 다시 찾는다.
pub(super) fn find_block<'a>(doc: &'a CadDocument, name: &str) -> Option<&'a BlockRecord> {
    if name.is_empty() {
        return None;
    }
    doc.block_records.get(name).or_else(|| doc.block_records.iter().find(|b| b.name.eq_ignore_ascii_case(name)))
}

/// 핸들로 블록 레코드를 찾는다.
pub(super) fn find_block_by_handle(doc: &CadDocument, handle: acadrust::Handle) -> Option<&BlockRecord> {
    doc.block_records.iter().find(|b| b.handle == handle)
}

impl<'a> Importer<'a> {
    fn new(doc: &'a CadDocument) -> Self {
        let mut importer = Self {
            doc,
            layers: vec![],
            by_name: HashMap::new(),
            by_style: HashMap::new(),
            entities: vec![],
            notes: BTreeMap::new(),
            work: 0,
            path: vec![],
        };
        let defaults = default_layers();
        for l in doc.layers.iter() {
            let key = l.name.to_lowercase();
            if importer.by_name.contains_key(&key) {
                continue;
            }
            let (line_type, lost) = line_type(&l.line_type);
            if lost {
                importer.count(Note::LineTypeLost);
            }
            let known = defaults.iter().find(|d| d.name == l.name);
            importer.by_name.insert(key, importer.layers.len());
            importer.layers.push(ImportedLayer {
                layer: Layer {
                    id: importer.layers.len() as u64 + 1,
                    name: l.name.clone(),
                    color: color(l.color).unwrap_or([255; 3]),
                    visible: !l.flags.off && !l.flags.frozen,
                    locked: l.flags.locked,
                    line_type,
                    extrudable: known.map_or(line_type == LineType::Continuous, |d| d.extrudable),
                },
                frozen: l.flags.frozen,
            });
        }
        importer
    }

    fn count(&mut self, note: Note) {
        *self.notes.entry(note).or_default() += 1;
    }

    fn spend(&mut self, amount: usize) -> Result<()> {
        self.work = self.work.saturating_add(amount);
        if self.work > MAX_WORK { Err(error("도면이 너무 커서 열 수 없습니다.")) } else { Ok(()) }
    }

    fn layer(&mut self, name: &str) -> usize {
        let layers = &mut self.layers;
        *self.by_name.entry(name.to_lowercase()).or_insert_with(|| {
            layers.push(ImportedLayer {
                layer: Layer {
                    id: layers.len() as u64 + 1,
                    name: name.into(),
                    color: [255; 3],
                    visible: true,
                    locked: false,
                    line_type: LineType::Continuous,
                    extrudable: true,
                },
                frozen: false,
            });
            layers.len() - 1
        })
    }

    /// `parent`는 이 객체를 담은 블록을 놓은 INSERT의 속성이다.
    fn style(&mut self, e: &EntityCommon, parent: Option<&Style>) -> Style {
        let layer = match parent {
            // 동결한 레이어의 INSERT는 내용의 레이어와 관계없이 통째로 보이지 않는다.
            Some(p) if e.layer == "0" || self.layers[p.layer].frozen => p.layer,
            _ => self.layer(&e.layer),
        };
        let own = &self.layers[layer].layer;
        let by_layer = (own.color, own.line_type);
        let color = match e.color {
            Color::ByBlock => parent.map_or([255; 3], |p| p.color),
            c => color(c).unwrap_or(by_layer.0),
        };
        let line_type = match e.linetype.to_uppercase().as_str() {
            "" | "BYLAYER" => by_layer.1,
            "BYBLOCK" => parent.map_or(LineType::Continuous, |p| p.line_type),
            name => {
                let (line_type, lost) = line_type(name);
                if lost {
                    self.count(Note::LineTypeLost);
                }
                line_type
            }
        };
        Style { layer, color, line_type, dimension: parent.is_some_and(|p| p.dimension) }
    }

    /// 커널은 색과 선종을 레이어에만 두므로, 레이어와 다른 속성의 객체는 갈라져 나온 레이어에 넣는다.
    fn layer_id(&mut self, s: &Style) -> u64 {
        let base = &self.layers[s.layer];
        if base.layer.color == s.color && base.layer.line_type == s.line_type {
            return base.layer.id;
        }
        let label = line_type_label(s.line_type);
        if let Some(&id) = self.by_style.get(&(s.layer, s.color, label)) {
            self.count(Note::StyleLayer);
            return id;
        }
        if self.by_style.len() >= MAX_STYLE_LAYERS {
            let id = base.layer.id;
            self.count(Note::StyleLost);
            return id;
        }
        let mut layer = Layer { id: self.layers.len() as u64 + 1, color: s.color, ..base.layer.clone() };
        layer.name = format!("{} · {}", base.layer.name, layer.color_hex());
        if layer.line_type != s.line_type {
            layer.name = format!("{} · {label}", layer.name);
            layer.line_type = s.line_type;
        }
        let (id, frozen) = (layer.id, base.frozen);
        self.layers.push(ImportedLayer { layer, frozen });
        self.by_style.insert((s.layer, s.color, label), id);
        self.count(Note::StyleLayer);
        id
    }

    /// 검증을 통과한 형상만 문서에 넣는다.
    fn push(&mut self, style: &Style, geometry: Geometry, t: Traits) -> Result<()> {
        if let Geometry::Polyline { vertices, .. } = &geometry {
            self.spend(vertices.len() / 8)?;
        }
        if geometry.validate().is_err() {
            self.count(Note::Invalid);
            return Ok(());
        }
        if t.curve || t.flattened {
            self.count(Note::Converted);
        }
        if t.curve {
            self.count(Note::Curve);
        }
        if t.flattened {
            self.count(Note::Flattened);
        }
        let layer = self.layer_id(style);
        let id = self.entities.len() as u64 + 1;
        self.entities.push(Entity { id, layer, construction: t.construction || style.dimension, geometry });
        Ok(())
    }

    fn warnings(&self) -> Vec<String> {
        let n = |note: Note| self.notes.get(&note).copied().unwrap_or(0);
        let mut out = vec![];
        let unsupported: Vec<_> = self
            .notes
            .iter()
            .filter_map(|(note, count)| match note {
                Note::Unsupported(name) => Some((name, count)),
                _ => None,
            })
            .collect();
        if !unsupported.is_empty() {
            let total: usize = unsupported.iter().map(|(_, count)| **count).sum();
            let kinds: Vec<_> = unsupported.iter().map(|(name, count)| format!("{name} {count}개")).collect();
            out.push(format!("지원하지 않는 객체 {total}개를 건너뛰었습니다. ({})", kinds.join(", ")));
        }
        for (&note, &count) in &self.notes {
            out.push(match note {
                Note::Unsupported(_) => continue,
                Note::Damaged => format!("손상된 기록 {count}개를 건너뛰었습니다."),
                Note::PaperSpace => "모형 공간이 비어 배치 공간(Paper Space)을 열었습니다.".into(),
                Note::Unitless => "도면 단위가 없어 mm로 열었습니다.".into(),
                Note::UnknownUnit(code) => format!("지원하지 않는 도면 단위(INSUNITS {code})를 mm로 열었습니다."),
                Note::Cycle => format!("순환 참조 블록 {count}개를 건너뛰었습니다."),
                Note::Depth => format!("{MAX_BLOCK_DEPTH}단계를 넘는 블록 {count}개를 건너뛰었습니다."),
                Note::MissingBlock => format!("정의가 없는 블록 {count}개를 건너뛰었습니다."),
                Note::ExternalReference => format!("외부 참조 {count}개를 건너뛰었습니다."),
                Note::Curve | Note::Flattened => continue,
                Note::Converted => {
                    let parts = [("곡선 근사", n(Note::Curve)), ("Z 좌표 투영", n(Note::Flattened))];
                    let parts: Vec<_> =
                        parts.iter().filter(|p| p.1 > 0).map(|(what, n)| format!("{what} {n}개")).collect();
                    format!("객체 {count}개를 선분 또는 평면으로 변환했습니다. ({})", parts.join(", "))
                }
                Note::Fill => format!("해치·솔리드 {count}개의 채움과 무늬를 빼고 경계만 옮겼습니다."),
                Note::HatchBoundary => {
                    format!("해치 {count}개의 경계 일부를 닫을 수 없어 열린 윤곽으로 남기거나 뺐습니다.")
                }
                Note::Dimension => format!("치수 {count}개를 선과 문자로 분해했습니다."),
                Note::StyleLayer => format!("레이어와 색·선종이 다른 객체 {count}개를 별도 레이어로 나눴습니다."),
                Note::StyleLost => format!("객체 {count}개의 개별 색·선종을 레이어 값으로 바꿨습니다."),
                Note::LineTypeLost => format!("지원하지 않는 선종 {count}개를 실선으로 바꿨습니다."),
                Note::Hidden => format!("숨겨진 객체 {count}개를 제외했습니다."),
                Note::Invalid => format!("크기가 0이거나 유효하지 않은 형상 {count}개를 건너뛰었습니다."),
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use acadrust::io::read::{ReadDiagnostic, ReadStage};

    /// 표본을 만들 쓰기 기능이 암호를 지원하지 않아, 리더가 내는 진단과 오류가 안내로 이어지는지만 본다.
    #[test]
    fn encryption_needs_an_explicit_diagnosis() {
        let locked = ReadDiagnostic::new("decryption-failed", ReadStage::FileHeader, "");
        let mut stats = ReadStats { diagnostics: vec![locked], ..Default::default() };
        assert!(is_locked(&stats));
        (stats.record_stream_read, stats.source_records, stats.decoded_source_records) = (true, 1, 1);
        assert!(!is_locked(&stats), "객체를 읽었으면 연다");
        assert!(!is_locked(&ReadStats::default()), "진단 없이 읽지 못한 파일은 손상으로 본다");
        assert_eq!(describe(DxfError::Decryption(String::new())), encrypted());
        assert!(encrypted().to_string().starts_with("암호화된 DWG는 열 수 없습니다."));
        assert_eq!(describe(DxfError::Parse(String::new())).to_string(), READ_FAILED);
    }
}
