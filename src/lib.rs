//! drift-harness — the reference leg and verdict machinery of the P2-A
//! engine-drift study (stage 1).
//!
//! Subcommands (PROTOCOL.md §6-§8; the order is enforced by run_all.sh and
//! by refusing to run without its frozen inputs):
//!
//!   measure       BVH (bvh-canon) + Bevy stream + calibration -> measurements.json
//!   declare-band  measurements.json -> band-declaration.json (frozen before verdicts)
//!   verdicts      frozen band -> all AgreementReport variants + adversarial + summary.json
//!
//! The reference stream: BVH file values (exact decimals -> f64 by the
//! declared rule) -> per-joint calibrated mapping (frozen constants from
//! scripts/calibrate.py) -> motion_replay_cert::quantize (Q16, outward
//! rounding) -> MotionProgram. The engine stream: the Bevy sampler's raw
//! f64 readings -> quantize -> MotionProgram. Both readers are labelled
//! Provenance::Real with the declared transform-space scope caveat.
//!
//! Packaging note: the experiment ran on 2026-12-30 with serde_json. This
//! crate packaging reads and writes the same documents with a std-only
//! JSON module so the published motion organs stay the only runtime deps.
//! The experiment findings are not remeasured here.
//!
//! ```
//! use drift_harness::{declare_b_decl, B_DESIGN, LADDER};
//!
//! assert_eq!(B_DESIGN, 16);
//! assert_eq!(LADDER[7], 128);
//! assert_eq!(declare_b_decl(88), Some(128));
//! assert_eq!(declare_b_decl(16), Some(16));
//! ```

#![forbid(unsafe_code)]

// Compile the README example under `cargo test`.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

pub mod json;

use std::collections::BTreeMap;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use bvh_canon::{Channel as BvhChannel, Decimal, Node, NodeKind};
use honest_core::{ClockId, Digest, Provenance, Sha256};
use motion_replay_cert::{
    compare_programs, quantize, AgreementReport, EventLog, Keyframe, LoggedEvent, MotionProgram,
    OffsetModel, QFormat, Reader, Stream,
};

use json::Value;

/// A priori design band frozen in PROTOCOL.md §6 before any measurement.
pub const B_DESIGN: i64 = 16;

/// Declared ladder from PROTOCOL.md §6.
pub const LADDER: [i64; 13] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096];

/// Smallest ladder value ≥ `max_abs`. Returns `None` when the measurement
/// exceeds the ladder.
pub fn declare_b_decl(max_abs: i64) -> Option<i64> {
    LADDER.iter().copied().find(|b| *b >= max_abs)
}

/// SHA-256 hex digest of `bytes`, using honest-core.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    let d = h.finalize();
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(64);
    for b in d.iter() {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0xf) as usize] as char);
    }
    s
}

fn arg(args: &[String], name: &str) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == name {
            return it.next().cloned();
        }
    }
    None
}

fn need(args: &[String], name: &str) -> Result<String, String> {
    arg(args, name).ok_or_else(|| format!("missing {name}"))
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn obj(pairs: Vec<(&str, Value)>) -> Value {
    let mut map = BTreeMap::new();
    for (k, v) in pairs {
        map.insert(k.to_string(), v);
    }
    Value::Object(map)
}

fn s(v: impl Into<String>) -> Value {
    Value::String(v.into())
}

fn n_i(v: i64) -> Value {
    Value::Number(v as f64)
}

fn n_u(v: u64) -> Value {
    Value::Number(v as f64)
}

fn n_usize(v: usize) -> Value {
    Value::Number(v as f64)
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a Value, String> {
    v.get(key)
        .ok_or_else(|| format!("missing JSON field {key}"))
}

fn field_str<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    field(v, key)?
        .as_str()
        .ok_or_else(|| format!("JSON field {key} is not a string"))
}

fn field_i64(v: &Value, key: &str) -> Result<i64, String> {
    field(v, key)?
        .as_i64()
        .ok_or_else(|| format!("JSON field {key} is not an integer"))
}

fn field_f64(v: &Value, key: &str) -> Result<f64, String> {
    field(v, key)?
        .as_f64()
        .ok_or_else(|| format!("JSON field {key} is not a number"))
}

fn field_obj<'a>(v: &'a Value, key: &str) -> Result<&'a BTreeMap<String, Value>, String> {
    field(v, key)?
        .as_object()
        .ok_or_else(|| format!("JSON field {key} is not an object"))
}

/// Declared decimal -> f64 rule (PROTOCOL.md §3): mantissa as f64 divided by
/// 10^(-exponent) as f64 for negative exponents (correctly-rounded IEEE
/// division); file decimals have <= 6 fraction digits, well inside exactness.
fn dec_to_f64(d: &Decimal) -> Result<f64, String> {
    let m = d.mantissa();
    let e = d.exponent();
    let m_f = m as f64;
    if e >= 0 {
        if e > 22 {
            return Err(format!("decimal exponent {e} out of declared range"));
        }
        Ok(m_f * 10f64.powi(e))
    } else {
        if -e > 22 {
            return Err(format!("decimal exponent {e} out of declared range"));
        }
        Ok(m_f / 10f64.powi(-e))
    }
}

// ------------------------------------------------------------------ math
// Same formulas as scripts/calibrate.py (f64 IEEE; differences are far below
// the Q16 quantisation unit and cannot change any quantised value).

fn mat_mul(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    out
}

fn rot_axis(ax: usize, rad: f64) -> [[f64; 3]; 3] {
    let (c, s) = (rad.cos(), rad.sin());
    match ax {
        0 => [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]],
        1 => [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]],
        _ => [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
    }
}

/// Shepperd's method, same branch order as calibrate.py.
fn mat_to_quat(r: &[[f64; 3]; 3]) -> [f64; 4] {
    let tr = r[0][0] + r[1][1] + r[2][2];
    let q = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        [
            (r[2][1] - r[1][2]) / s,
            (r[0][2] - r[2][0]) / s,
            (r[1][0] - r[0][1]) / s,
            0.25 * s,
        ]
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        let s = (1.0 + r[0][0] - r[1][1] - r[2][2]).sqrt() * 2.0;
        [
            0.25 * s,
            (r[0][1] + r[1][0]) / s,
            (r[0][2] + r[2][0]) / s,
            (r[2][1] - r[1][2]) / s,
        ]
    } else if r[1][1] > r[2][2] {
        let s = (1.0 + r[1][1] - r[0][0] - r[2][2]).sqrt() * 2.0;
        [
            (r[0][1] + r[1][0]) / s,
            0.25 * s,
            (r[1][2] + r[2][1]) / s,
            (r[0][2] - r[2][0]) / s,
        ]
    } else {
        let s = (1.0 + r[2][2] - r[0][0] - r[1][1]).sqrt() * 2.0;
        [
            (r[0][2] + r[2][0]) / s,
            (r[1][2] + r[2][1]) / s,
            0.25 * s,
            (r[1][0] - r[0][1]) / s,
        ]
    };
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
}

fn q_mul(a: &[f64; 4], b: &[f64; 4]) -> [f64; 4] {
    let (ax, ay, az, aw) = (a[0], a[1], a[2], a[3]);
    let (bx, by, bz, bw) = (b[0], b[1], b[2], b[3]);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// File joint rotation under a composition order ("xyz" means apply x first:
/// R = R_z * R_y * R_x for "zyx"-style strings; identical loop to
/// calibrate.py: R = ((I * R_first) * R_second) * R_third).
fn quat_composed(perm: &str, z: f64, x: f64, y: f64) -> [f64; 4] {
    let deg_to_rad = std::f64::consts::PI / 180.0;
    let ang = |axis: u8| -> f64 {
        match axis {
            b'x' => x * deg_to_rad,
            b'y' => y * deg_to_rad,
            _ => z * deg_to_rad,
        }
    };
    let mut r = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for b in perm.bytes() {
        let axis = match b {
            b'x' => 0,
            b'y' => 1,
            _ => 2,
        };
        r = mat_mul(&r, &rot_axis(axis, ang(b)));
    }
    mat_to_quat(&r)
}

fn apply_g(qf: &[f64; 4], g: &[f64; 4], side: &str) -> Result<[f64; 4], String> {
    match side {
        "left" => Ok(q_mul(g, qf)),
        "right" => Ok(q_mul(qf, g)),
        other => Err(format!("unknown G side {other}")),
    }
}

// ------------------------------------------------------------------ calibration

struct CalibJoint {
    perm: String,
    side: String,
    g: Vec<f64>,
}

struct TransMapping {
    perm: Vec<usize>,
    signs: Vec<i32>,
    max_err: f64,
}

struct Calib {
    status: String,
    rotation: BTreeMap<String, CalibJoint>,
    excluded: BTreeMap<String, Value>,
    translation: Option<TransMapping>,
}

fn parse_f64_array(v: &Value, what: &str) -> Result<Vec<f64>, String> {
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{what} is not an array"))?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        out.push(
            item.as_f64()
                .ok_or_else(|| format!("{what} contains a non-number"))?,
        );
    }
    Ok(out)
}

fn parse_usize_array(v: &Value, what: &str) -> Result<Vec<usize>, String> {
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{what} is not an array"))?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let n = item
            .as_i64()
            .ok_or_else(|| format!("{what} contains a non-integer"))?;
        if n < 0 {
            return Err(format!("{what} contains a negative index"));
        }
        out.push(n as usize);
    }
    Ok(out)
}

fn parse_i32_array(v: &Value, what: &str) -> Result<Vec<i32>, String> {
    let arr = v
        .as_array()
        .ok_or_else(|| format!("{what} is not an array"))?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let n = item
            .as_i64()
            .ok_or_else(|| format!("{what} contains a non-integer"))?;
        out.push(n as i32);
    }
    Ok(out)
}

fn parse_calib(text: &str) -> Result<Calib, String> {
    let v = json::parse(text).map_err(|e| format!("parse calibration: {e}"))?;
    let status = field_str(&v, "status")?.to_string();
    let rot_map = field_obj(&v, "rotation_calibratable")?;
    let mut rotation = BTreeMap::new();
    for (name, joint) in rot_map {
        let perm = field_str(joint, "perm")?.to_string();
        let side = field_str(joint, "side")?.to_string();
        let g = parse_f64_array(field(joint, "G")?, "G")?;
        if g.len() != 4 {
            return Err(format!("joint {name} G length {} != 4", g.len()));
        }
        rotation.insert(name.clone(), CalibJoint { perm, side, g });
    }
    let excluded = field_obj(&v, "rotation_excluded")?.clone();
    let translation = match v.get("translation_mapping") {
        None | Some(Value::Null) => None,
        Some(t) => Some(TransMapping {
            perm: parse_usize_array(field(t, "perm")?, "translation perm")?,
            signs: parse_i32_array(field(t, "signs")?, "translation signs")?,
            max_err: field_f64(t, "max_err")?,
        }),
    };
    Ok(Calib {
        status,
        rotation,
        excluded,
        translation,
    })
}

// ------------------------------------------------------------------ BVH leg

struct JointInfo {
    name: String,
    chan_start: usize,
    channels: Vec<BvhChannel>,
}

struct BvhLeg {
    joints: Vec<JointInfo>,
    motion: Vec<Vec<f64>>,
    digest_hex: String,
}

fn walk_node(
    node: &Node,
    parent: Option<usize>,
    acc: &mut Vec<JointInfo>,
    flat: &mut usize,
) -> Result<(), String> {
    let name = node
        .name
        .clone()
        .ok_or_else(|| "unnamed node".to_string())?;
    acc.push(JointInfo {
        name,
        chan_start: *flat,
        channels: node.channels.clone(),
    });
    *flat += node.channels.len();
    let idx = acc.len() - 1;
    for child in node.children.iter() {
        if child.kind == NodeKind::End {
            // end sites carry no channels and are excluded by declaration
            continue;
        }
        walk_node(child, Some(idx), acc, flat)?;
    }
    let _ = parent;
    Ok(())
}

fn load_bvh(path: &str) -> Result<BvhLeg, String> {
    let bytes = fs::read(path).map_err(|e| format!("read {path}: {e}"))?;
    let bvh = bvh_canon::parse(&bytes).map_err(|e| format!("bvh parse: {e:?}"))?;
    let mut joints = Vec::new();
    let mut flat = 0usize;
    walk_node(&bvh.root, None, &mut joints, &mut flat)?;
    let mut motion = Vec::new();
    for row in bvh.motion.values.chunks(bvh.total_channels()) {
        let mut converted = Vec::with_capacity(row.len());
        for d in row {
            converted.push(dec_to_f64(d)?);
        }
        motion.push(converted);
    }
    Ok(BvhLeg {
        joints,
        motion,
        digest_hex: sha256_hex(&bytes),
    })
}

// ------------------------------------------------------------------ streams

#[derive(Clone)]
struct ChannelSpec {
    name: String,
    joint: String,
    /// "t0"/"t1"/"t2" or "r0".."r3"
    comp: String,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Translation,
    Rotation,
}

/// Build the declared channel list: root translations (t0..t2), then the
/// calibratable joints in BVH DFS order, each with r0..r3.
fn declared_channels(bvh: &BvhLeg, calib: &Calib) -> Vec<ChannelSpec> {
    let mut specs = Vec::new();
    // root translations first
    for c in 0..3 {
        specs.push(ChannelSpec {
            name: format!("root:t{c}"),
            joint: "root".to_string(),
            comp: format!("t{c}"),
            kind: Kind::Translation,
        });
    }
    // calibratable rotation joints in DFS order
    for j in &bvh.joints {
        if j.name == "root" {
            continue;
        }
        if calib.rotation.contains_key(&j.name) {
            for c in 0..4 {
                specs.push(ChannelSpec {
                    name: format!("{}:r{c}", j.name),
                    joint: j.name.clone(),
                    comp: format!("r{c}"),
                    kind: Kind::Rotation,
                });
            }
        }
    }
    // declared order: root:r0..r3 right after root translations.
    let mut root_rots = Vec::new();
    if calib.rotation.contains_key("root") {
        for c in 0..4 {
            root_rots.push(ChannelSpec {
                name: format!("root:r{c}"),
                joint: "root".to_string(),
                comp: format!("r{c}"),
                kind: Kind::Rotation,
            });
        }
    }
    // insert root rotations after the root translations
    let mut out = Vec::new();
    for spec in specs {
        let is_root_t2 = spec.name == "root:t2";
        out.push(spec);
        if is_root_t2 {
            out.extend(root_rots.iter().cloned());
        }
    }
    out
}

fn joint_angles_at(bvh: &BvhLeg, j: &JointInfo, frame: usize) -> (f64, f64, f64) {
    let row = &bvh.motion[frame];
    let mut zx: Option<f64> = None;
    let mut xx: Option<f64> = None;
    let mut yx: Option<f64> = None;
    for (k, ch) in j.channels.iter().enumerate() {
        match ch {
            BvhChannel::Zrotation => zx = Some(row[j.chan_start + k]),
            BvhChannel::Xrotation => xx = Some(row[j.chan_start + k]),
            BvhChannel::Yrotation => yx = Some(row[j.chan_start + k]),
            _ => {}
        }
    }
    (zx.unwrap_or(0.0), xx.unwrap_or(0.0), yx.unwrap_or(0.0))
}

fn comp_index(comp: &str) -> Result<usize, String> {
    comp.get(1..)
        .ok_or_else(|| format!("bad component {comp}"))?
        .parse()
        .map_err(|_| format!("bad component {comp}"))
}

/// Reference f64 stream: [channel][frame] values.
fn reference_streams(
    bvh: &BvhLeg,
    calib: &Calib,
    specs: &[ChannelSpec],
    frames: u64,
) -> Result<Vec<Vec<f64>>, String> {
    let jidx: BTreeMap<String, usize> = bvh
        .joints
        .iter()
        .enumerate()
        .map(|(i, j)| (j.name.clone(), i))
        .collect();
    let trans = calib
        .translation
        .as_ref()
        .ok_or_else(|| "translation mapping missing".to_string())?;
    let mut out: Vec<Vec<f64>> = vec![Vec::with_capacity(frames as usize); specs.len()];
    for f in 0..frames as usize {
        for (si, spec) in specs.iter().enumerate() {
            let v = match spec.kind {
                Kind::Translation => {
                    let j = &bvh.joints[*jidx
                        .get(&spec.joint)
                        .ok_or_else(|| format!("unknown joint {}", spec.joint))?];
                    let row = &bvh.motion[f];
                    // position channels of the joint, in declaration order
                    let pos: Vec<usize> = j
                        .channels
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| {
                            matches!(
                                c,
                                BvhChannel::Xposition
                                    | BvhChannel::Yposition
                                    | BvhChannel::Zposition
                            )
                        })
                        .map(|(k, _)| k)
                        .collect();
                    let comp = comp_index(&spec.comp)?;
                    let src = *trans
                        .perm
                        .get(comp)
                        .ok_or_else(|| format!("translation perm missing component {comp}"))?;
                    let chan = *pos.get(src).ok_or_else(|| {
                        format!("joint {} has no position channel {src}", spec.joint)
                    })?;
                    let fp = row[j.chan_start + chan];
                    let sign = *trans
                        .signs
                        .get(comp)
                        .ok_or_else(|| format!("translation signs missing component {comp}"))?;
                    sign as f64 * fp
                }
                Kind::Rotation => {
                    let j = &bvh.joints[*jidx
                        .get(&spec.joint)
                        .ok_or_else(|| format!("unknown joint {}", spec.joint))?];
                    let (z, x, y) = joint_angles_at(bvh, j, f);
                    let cj = calib
                        .rotation
                        .get(&spec.joint)
                        .ok_or_else(|| format!("joint {} not calibratable", spec.joint))?;
                    let qf = quat_composed(&cj.perm, z, x, y);
                    let g = [cj.g[0], cj.g[1], cj.g[2], cj.g[3]];
                    let q = apply_g(&qf, &g, &cj.side)?;
                    let comp = comp_index(&spec.comp)?;
                    q[comp]
                }
            };
            out[si].push(v);
        }
    }
    Ok(out)
}

/// Bevy f64 stream from the sampler JSON: [channel][frame].
fn bevy_streams(path: &str, specs: &[ChannelSpec]) -> Result<Vec<Vec<f64>>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
    let v = json::parse(&text).map_err(|e| format!("parse stream: {e}"))?;
    let data = field_obj(&v, "data")?;
    // map node last-segment -> channel key
    let mut node_keys: BTreeMap<String, String> = BTreeMap::new();
    for key in data.keys() {
        let (node_path, prop) = key
            .rsplit_once('|')
            .ok_or_else(|| format!("bad key {key}"))?;
        let last = node_path
            .rsplit('/')
            .next()
            .unwrap_or(node_path)
            .to_string();
        let entry = format!("{last}|{prop}");
        if node_keys.insert(entry.clone(), key.clone()).is_some() {
            return Err(format!("duplicate node channel {entry}"));
        }
    }
    let mut out: Vec<Vec<f64>> = vec![Vec::new(); specs.len()];
    for (si, spec) in specs.iter().enumerate() {
        let prop = match spec.kind {
            Kind::Translation => "translation",
            Kind::Rotation => "rotation",
        };
        let key = node_keys
            .get(&format!("{}|{prop}", spec.joint))
            .cloned()
            .ok_or_else(|| format!("no bevy channel for {}:{}", spec.joint, prop))?;
        let vals = data
            .get(&key)
            .and_then(|v| v.as_array())
            .ok_or_else(|| format!("channel array missing for {key}"))?;
        let ncomp = match spec.kind {
            Kind::Translation => 3,
            Kind::Rotation => 4,
        };
        let comp = comp_index(&spec.comp)?;
        let mut col = Vec::with_capacity(vals.len() / ncomp);
        for frame in 0..vals.len() / ncomp {
            let item = vals
                .get(frame * ncomp + comp)
                .ok_or_else(|| format!("short channel {key}"))?;
            col.push(
                item.as_f64()
                    .ok_or_else(|| format!("non-number in channel {key}"))?,
            );
        }
        out[si] = col;
    }
    Ok(out)
}

// ------------------------------------------------------------------ programs

fn quantize_col(values: &[f64], q: &QFormat) -> Result<(Vec<i64>, usize), String> {
    let mut ints = Vec::with_capacity(values.len());
    let mut w0 = 0usize;
    for v in values {
        let r = quantize(*v, q).map_err(|e| format!("quantize: {e:?}"))?;
        if r.width() == 0 {
            w0 += 1;
        }
        ints.push(r.q);
    }
    Ok((ints, w0))
}

struct Stats {
    ref_width0: usize,
    ref_width1: usize,
    bevy_width0: usize,
    bevy_width1: usize,
}

fn build_program(
    refs: &[Vec<f64>],
    bevy: &[Vec<f64>],
    specs: &[ChannelSpec],
    frames: u64,
) -> Result<(MotionProgram, MotionProgram, Stats), String> {
    let q = QFormat::q16();
    let mut streams = Vec::with_capacity(specs.len());
    for (i, _) in specs.iter().enumerate() {
        streams.push(Stream {
            channel: i as i32,
            q,
        });
    }
    let mut ref_keys = Vec::with_capacity(specs.len() * frames as usize);
    let mut bevy_keys = Vec::with_capacity(specs.len() * frames as usize);
    let (mut rw0, mut rw1, mut bw0, mut bw1) = (0usize, 0usize, 0usize, 0usize);
    for f in 0..frames {
        for (si, _) in specs.iter().enumerate() {
            let (ri, w0r) = quantize_col(&refs[si][f as usize..f as usize + 1], &q)?;
            ref_keys.push(Keyframe {
                frame: f,
                channel: si as i32,
                value: ri[0],
            });
            rw0 += w0r;
            rw1 += 1 - w0r;
            let (bi, w0b) = quantize_col(&bevy[si][f as usize..f as usize + 1], &q)?;
            bevy_keys.push(Keyframe {
                frame: f,
                channel: si as i32,
                value: bi[0],
            });
            bw0 += w0b;
            bw1 += 1 - w0b;
        }
    }
    let prog_ref = MotionProgram {
        frame_count: frames,
        streams: streams.clone(),
        keys: ref_keys,
    };
    let prog_bevy = MotionProgram {
        frame_count: frames,
        streams,
        keys: bevy_keys,
    };
    prog_ref
        .validate()
        .map_err(|e| format!("ref program invalid: {e:?}"))?;
    prog_bevy
        .validate()
        .map_err(|e| format!("bevy program invalid: {e:?}"))?;
    let stats = Stats {
        ref_width0: rw0,
        ref_width1: rw1,
        bevy_width0: bw0,
        bevy_width1: bw1,
    };
    Ok((prog_ref, prog_bevy, stats))
}

fn event_log(clock: ClockId, source: &str, frames: u64) -> EventLog {
    EventLog {
        clock,
        source: source.to_string(),
        provenance: Provenance::Real,
        events: (0..frames)
            .map(|f| LoggedEvent {
                event: f as u32,
                frame: f as i64,
            })
            .collect(),
    }
}

fn make_readers(
    prog_ref: &MotionProgram,
    prog_bevy: &MotionProgram,
    frames: u64,
    bvh_digest: &str,
    glb_digest: &str,
    stream_digest: &str,
) -> Vec<Reader> {
    vec![
        Reader {
            name: "reference-bvh-canon-0.1.0".to_string(),
            program: prog_ref.clone(),
            log: event_log(
                ClockId(1),
                &format!("bvh-canon/accad_swagger.bvh sha256:{bvh_digest}"),
                frames,
            ),
        },
        Reader {
            name: "bevy-headless-0.20.1".to_string(),
            program: prog_bevy.clone(),
            log: event_log(
                ClockId(2),
                &format!(
                    "bevy-sampler/clip.glb sha256:{glb_digest} stream-sha256:{stream_digest} frames={frames}"
                ),
                frames,
            ),
        },
    ]
}

fn load_calibrated(path: &str) -> Result<Calib, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
    let calib = parse_calib(&text)?;
    if calib.status != "CALIBRATED" {
        return Err(format!("calibration status is {} — refusing", calib.status));
    }
    Ok(calib)
}

fn check_lengths(
    specs: &[ChannelSpec],
    refs: &[Vec<f64>],
    bevy: &[Vec<f64>],
    frames: u64,
) -> Result<(), String> {
    for (si, spec) in specs.iter().enumerate() {
        if refs[si].len() != frames as usize {
            return Err(format!(
                "ref channel {} length {} != {frames}",
                spec.name,
                refs[si].len()
            ));
        }
        if bevy[si].len() != frames as usize {
            return Err(format!(
                "bevy channel {} length {} != {frames}",
                spec.name,
                bevy[si].len()
            ));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ measure

/// Run the measure subcommand. Writes measurements with no verdict fields.
pub fn cmd_measure(args: &[String]) -> Result<(), String> {
    let bvh_path = need(args, "--bvh")?;
    let stream_path = need(args, "--bevy-stream")?;
    let calib_path = need(args, "--calibration")?;
    let glb_path = need(args, "--glb")?;
    let out_path = need(args, "--out")?;
    let frames: u64 = need(args, "--frames")?
        .parse()
        .map_err(|_| "bad --frames".to_string())?;

    let calib = load_calibrated(&calib_path)?;
    let bvh = load_bvh(&bvh_path)?;
    let specs = declared_channels(&bvh, &calib);
    let refs = reference_streams(&bvh, &calib, &specs, frames)?;
    let bevy = bevy_streams(&stream_path, &specs)?;
    check_lengths(&specs, &refs, &bevy, frames)?;

    let (prog_ref, prog_bevy, stats) = build_program(&refs, &bevy, &specs, frames)?;
    let comp =
        compare_programs(&prog_ref, &prog_bevy, 16).map_err(|e| format!("compare: {e:?}"))?;

    // per-channel deviations + motion energies
    let n_windows = (frames / 16 + u64::from(frames % 16 != 0)) as usize;
    let mut per_window: Vec<i128> = vec![0; n_windows];
    let ra =
        motion_replay_cert::Resolved::new(&prog_ref).map_err(|e| format!("resolve ref: {e:?}"))?;
    let rb = motion_replay_cert::Resolved::new(&prog_bevy)
        .map_err(|e| format!("resolve bevy: {e:?}"))?;
    let mut channels = Vec::new();
    for (si, spec) in specs.iter().enumerate() {
        let va = &ra.values[si];
        let vb = &rb.values[si];
        let mut maxd: i128 = 0;
        for f in 0..frames as usize {
            let d = (va[f] as i128 - vb[f] as i128).abs();
            if d > maxd {
                maxd = d;
            }
            let w = f / 16;
            if w < per_window.len() && d > per_window[w] {
                per_window[w] = d;
            }
        }
        let me_b = bevy[si].iter().cloned().fold(f64::MIN, f64::max)
            - bevy[si].iter().cloned().fold(f64::MAX, f64::min);
        let me_r = refs[si].iter().cloned().fold(f64::MIN, f64::max)
            - refs[si].iter().cloned().fold(f64::MAX, f64::min);
        channels.push(obj(vec![
            ("name", s(spec.name.clone())),
            ("max_abs_dev_q16", Value::Number(maxd as f64)),
            ("motion_energy_bevy", Value::Number(me_b)),
            ("motion_energy_ref", Value::Number(me_r)),
        ]));
    }

    let glb_bytes = fs::read(&glb_path).map_err(|e| format!("read {glb_path}: {e}"))?;
    let stream_bytes = fs::read(&stream_path).map_err(|e| format!("read {stream_path}: {e}"))?;
    let calib_bytes = fs::read(&calib_path).map_err(|e| format!("read {calib_path}: {e}"))?;
    let bvh_bytes = fs::read(&bvh_path).map_err(|e| format!("read {bvh_path}: {e}"))?;

    let inputs = obj(vec![
        ("bvh_sha256", s(sha256_hex(&bvh_bytes))),
        ("glb_sha256", s(sha256_hex(&glb_bytes))),
        ("bevy_stream_sha256", s(sha256_hex(&stream_bytes))),
        ("calibration_sha256", s(sha256_hex(&calib_bytes))),
    ]);

    let calibratable: Vec<Value> = calib.rotation.keys().cloned().map(Value::String).collect();
    let excluded_names: Vec<Value> = calib.excluded.keys().cloned().map(Value::String).collect();
    let translation = match &calib.translation {
        Some(t) => obj(vec![
            (
                "perm",
                Value::Array(t.perm.iter().map(|p| n_usize(*p)).collect()),
            ),
            (
                "signs",
                Value::Array(t.signs.iter().map(|p| n_i(i64::from(*p))).collect()),
            ),
            ("max_err", Value::Number(t.max_err)),
        ]),
        None => Value::Null,
    };
    let calibration_summary = obj(vec![
        ("status", s(calib.status.clone())),
        ("calibratable_joints", Value::Array(calibratable)),
        ("excluded_joints", Value::Array(excluded_names)),
        (
            "excluded_best_spreads",
            Value::Object(calib.excluded.clone()),
        ),
        ("translation_mapping", translation),
    ]);

    let widths = obj(vec![
        ("reference_width0", n_usize(stats.ref_width0)),
        ("reference_width1", n_usize(stats.ref_width1)),
        ("bevy_width0", n_usize(stats.bevy_width0)),
        ("bevy_width1", n_usize(stats.bevy_width1)),
    ]);

    let provenance = obj(vec![
        (
            "reference",
            s("REAL (bvh-canon 0.1.0 reading of the fetched ACCAD file; exact decimals -> f64 by the declared rule)"),
        ),
        (
            "engine",
            s("REAL (bevy_animation 0.20.1 AnimationClip::sample_clamped at pinned times over the Blender-exported glTF)"),
        ),
        (
            "scope_caveat",
            s("agreement is over joint transform values, not rendered images (L3 §5 limitation applies)"),
        ),
    ]);

    let first_window = match comp.divergence.first {
        Some(w) => n_u(w),
        None => Value::Null,
    };
    let first_frame = match comp.first_divergent_frame {
        Some(f) => n_u(f),
        None => Value::Null,
    };

    let m = obj(vec![
        ("schema", s("engine-drift/measurements/v0")),
        ("generated_unix", n_u(now_unix())),
        ("inputs", inputs),
        ("frame_count", n_u(frames)),
        ("channel_count", n_usize(specs.len())),
        ("channels", Value::Array(channels)),
        (
            "max_abs_deviation_q16",
            Value::Number(comp.max_abs_deviation as f64),
        ),
        ("first_divergent_window", first_window),
        ("first_divergent_frame", first_frame),
        ("compared_windows", n_u(comp.divergence.compared)),
        (
            "per_window_max_q16",
            Value::Array(
                per_window
                    .iter()
                    .map(|v| Value::Number(*v as f64))
                    .collect(),
            ),
        ),
        ("quantization_widths", widths),
        ("calibration", calibration_summary),
        ("provenance", provenance),
        (
            "no_verdict_fields",
            s("this file carries NO verdict; verdicts live in verdict-*.json"),
        ),
    ]);
    fs::write(&out_path, json::to_pretty(&m).as_bytes())
        .map_err(|e| format!("write {out_path}: {e}"))?;
    println!(
        "drift-harness measure: wrote {out_path} (channels={}, max_abs_dev={} Q16 units, first_divergent_frame={:?})",
        specs.len(),
        comp.max_abs_deviation,
        comp.first_divergent_frame
    );
    Ok(())
}

// ------------------------------------------------------------------ declare-band

/// Declare B_decl from a measurements file. B_design stays 16.
pub fn cmd_declare_band(args: &[String]) -> Result<(), String> {
    let meas_path = need(args, "--measurements")?;
    let out_path = need(args, "--out")?;
    let text = fs::read_to_string(&meas_path).map_err(|e| format!("read {meas_path}: {e}"))?;
    let v = json::parse(&text).map_err(|e| format!("parse: {e}"))?;
    let max_abs = field_i64(&v, "max_abs_deviation_q16")?;
    let bytes = fs::read(&meas_path).map_err(|e| format!("read {meas_path}: {e}"))?;
    let b_decl =
        declare_b_decl(max_abs).ok_or_else(|| format!("max_abs {max_abs} exceeds ladder"))?;
    let d = obj(vec![
        ("schema", s("engine-drift/band-declaration/v0")),
        ("generated_unix", n_u(now_unix())),
        ("b_design", n_i(B_DESIGN)),
        ("b_decl", n_i(b_decl)),
        (
            "ladder",
            Value::Array(LADDER.iter().copied().map(n_i).collect()),
        ),
        ("max_abs_deviation_q16", n_i(max_abs)),
        ("measurements_sha256", s(sha256_hex(&bytes))),
        ("frozen_before_verdict", Value::Bool(true)),
        (
            "rule",
            s("PROTOCOL.md §6: B_decl = smallest ladder value >= measured max_abs_deviation, frozen before any verdict runs; never re-fit after."),
        ),
    ]);
    fs::write(&out_path, json::to_pretty(&d).as_bytes())
        .map_err(|e| format!("write {out_path}: {e}"))?;
    println!(
        "drift-harness declare-band: B_design=16, B_decl={b_decl} (max_abs={max_abs} Q16) -> {out_path}"
    );
    Ok(())
}

// ------------------------------------------------------------------ verdicts

struct BandDeclFile {
    b_design: i64,
    b_decl: i64,
    max_abs_deviation_q16: i64,
    frozen_before_verdict: bool,
}

fn parse_band(text: &str) -> Result<BandDeclFile, String> {
    let v = json::parse(text).map_err(|e| format!("parse band decl: {e}"))?;
    let frozen = field(&v, "frozen_before_verdict")?
        .as_bool()
        .ok_or_else(|| "frozen_before_verdict is not a bool".to_string())?;
    Ok(BandDeclFile {
        b_design: field_i64(&v, "b_design")?,
        b_decl: field_i64(&v, "b_decl")?,
        max_abs_deviation_q16: field_i64(&v, "max_abs_deviation_q16")?,
        frozen_before_verdict: frozen,
    })
}

struct VerdictRow {
    file: String,
    verdict: String,
    claim: String,
    band: Option<i64>,
    max_abs: i128,
    first_divergent_frame: Option<u64>,
    offsets: String,
    reverify: String,
}

fn issue_variant(
    out_dir: &str,
    name: &str,
    band: Option<i64>,
    h: i64,
    readers: &[Reader],
    decl_lo: i64,
    decl_hi: i64,
) -> Result<VerdictRow, String> {
    let model = OffsetModel::new(decl_lo, decl_hi, h, 1).map_err(|e| format!("model: {e:?}"))?;
    let report = AgreementReport::issue(readers, &model, 16, band)
        .map_err(|e| format!("{name}: issue: {e:?}"))?;
    let reverify = report
        .reverify()
        .map_err(|e| format!("{name}: reverify: {e:?}"))?;
    let offsets: Vec<String> = report
        .offsets
        .iter()
        .map(|o| format!("clock{}:[{},{}]", o.clock.0, o.lo, o.hi))
        .collect();
    let json_text = report
        .to_json()
        .map_err(|e| format!("{name}: json: {e:?}"))?;
    let path = format!("{out_dir}/{name}.json");
    fs::write(&path, json_text.as_bytes()).map_err(|e| format!("write {path}: {e}"))?;
    Ok(VerdictRow {
        file: path,
        verdict: report.verdict.code().to_string(),
        claim: report.claim.code().to_string(),
        band,
        max_abs: report.max_abs_deviation,
        first_divergent_frame: report.first_divergent_frame,
        offsets: offsets.join(" "),
        reverify: reverify.code().to_string(),
    })
}

/// Run the verdicts subcommand against a frozen band declaration.
pub fn cmd_verdicts(args: &[String]) -> Result<(), String> {
    let bvh_path = need(args, "--bvh")?;
    let stream_path = need(args, "--bevy-stream")?;
    let calib_path = need(args, "--calibration")?;
    let glb_path = need(args, "--glb")?;
    let band_path = need(args, "--band-decl")?;
    let out_dir = need(args, "--out-dir")?;
    let frames: u64 = need(args, "--frames")?
        .parse()
        .map_err(|_| "bad --frames".to_string())?;
    let stream_run_b = arg(args, "--stream-run-b");

    let band_text = fs::read_to_string(&band_path).map_err(|e| format!("read {band_path}: {e}"))?;
    let band = parse_band(&band_text)?;
    if !band.frozen_before_verdict {
        return Err("band declaration not frozen".to_string());
    }

    let calib = load_calibrated(&calib_path)?;
    let bvh = load_bvh(&bvh_path)?;
    let specs = declared_channels(&bvh, &calib);
    let refs = reference_streams(&bvh, &calib, &specs, frames)?;
    let bevy = bevy_streams(&stream_path, &specs)?;
    let (prog_ref, prog_bevy, _stats) = build_program(&refs, &bevy, &specs, frames)?;

    let glb_bytes = fs::read(&glb_path).map_err(|e| format!("read glb: {e}"))?;
    let stream_bytes = fs::read(&stream_path).map_err(|e| format!("read stream: {e}"))?;
    let readers = make_readers(
        &prog_ref,
        &prog_bevy,
        frames,
        &bvh.digest_hex,
        &sha256_hex(&glb_bytes),
        &sha256_hex(&stream_bytes),
    );

    let mut rows: Vec<VerdictRow> = Vec::new();
    rows.push(issue_variant(
        &out_dir,
        "verdict-primary",
        Some(band.b_decl),
        1,
        &readers,
        -1,
        1,
    )?);
    rows.push(issue_variant(
        &out_dir,
        "verdict-design-band",
        Some(band.b_design),
        1,
        &readers,
        -1,
        1,
    )?);
    rows.push(issue_variant(
        &out_dir,
        "verdict-unbounded",
        None,
        1,
        &readers,
        -1,
        1,
    )?);
    for h in 1..=4 {
        rows.push(issue_variant(
            &out_dir,
            &format!("verdict-offsets-h{h}"),
            Some(band.b_decl),
            h,
            &readers,
            -1,
            1,
        )?);
    }
    // Supplementary D4 control: a WIDER declared offset range, so the
    // observation-half-width widening is observable (the primary model's
    // declared [-1,1] range dominates and caps the set — measured fact,
    // recorded in summary). The primary verdict's model stays frozen.
    for h in 1..=4 {
        rows.push(issue_variant(
            &out_dir,
            &format!("verdict-offsets-wide-h{h}"),
            Some(band.b_decl),
            h,
            &readers,
            -8,
            8,
        )?);
    }

    // ---- adversarial: +10 deg local-Z injection into the Bevy reader's head
    // joint from frame 320 onward (PROTOCOL.md §8 D3).
    let inj_joint = "head";
    let mut adv_bevy = bevy.clone();
    if !specs
        .iter()
        .any(|s| s.joint == inj_joint && s.kind == Kind::Rotation)
    {
        return Err(format!(
            "adversarial joint {inj_joint} has no rotation streams"
        ));
    }
    // rotate the whole quaternion: q' = q * quat(10 deg about local Z)
    let half = 5.0f64.to_radians();
    let qz = [0.0f64, 0.0f64, half.sin(), half.cos()];
    // recompute the four head components per frame from the injected quaternion
    let head_specs: Vec<usize> = specs
        .iter()
        .enumerate()
        .filter(|(_, s)| s.joint == inj_joint && s.kind == Kind::Rotation)
        .map(|(i, _)| i)
        .collect();
    if head_specs.len() != 4 {
        return Err(format!(
            "adversarial joint {inj_joint} has {} rotation streams, expected 4",
            head_specs.len()
        ));
    }
    for f in 320..frames {
        let fi = f as usize;
        let q = [
            adv_bevy[head_specs[0]][fi],
            adv_bevy[head_specs[1]][fi],
            adv_bevy[head_specs[2]][fi],
            adv_bevy[head_specs[3]][fi],
        ];
        let q2 = q_mul(&q, &qz);
        for (c, si) in head_specs.iter().enumerate() {
            adv_bevy[*si][fi] = q2[c];
        }
    }
    let (_prog_ref2, prog_bevy_adv, _s2) = build_program(&refs, &adv_bevy, &specs, frames)?;
    let adv_readers = make_readers(
        &prog_ref,
        &prog_bevy_adv,
        frames,
        &bvh.digest_hex,
        &sha256_hex(&glb_bytes),
        &sha256_hex(&stream_bytes),
    );
    rows.push(issue_variant(
        &out_dir,
        "adversarial-verdict",
        Some(band.b_decl),
        1,
        &adv_readers,
        -1,
        1,
    )?);

    // ---- adversarial localization diagnostic: per-window max deviations;
    // the first window exceeding B_decl localises the injection (baseline
    // f32 noise stays below B_decl by construction of the band).
    let ra_adv =
        motion_replay_cert::Resolved::new(&prog_ref).map_err(|e| format!("resolve ref: {e:?}"))?;
    let rb_adv = motion_replay_cert::Resolved::new(&prog_bevy_adv)
        .map_err(|e| format!("resolve adv: {e:?}"))?;
    let n_windows = (frames / 16 + u64::from(frames % 16 != 0)) as usize;
    let mut adv_window_max = vec![0i128; n_windows];
    for si in 0..specs.len() {
        for f in 0..frames as usize {
            let d = (ra_adv.values[si][f] as i128 - rb_adv.values[si][f] as i128).abs();
            let w = f / 16;
            if w < n_windows && d > adv_window_max[w] {
                adv_window_max[w] = d;
            }
        }
    }
    let first_adv_window = adv_window_max.iter().position(|m| *m > band.b_decl as i128);
    let adv_loc = obj(vec![
        ("schema", s("engine-drift/adversarial-localization/v0")),
        (
            "injection",
            s("10 deg local-Z on head, q' = q*quat(10deg), from frame 320, bevy reader"),
        ),
        (
            "rule",
            s("first window (16 frames) whose max deviation exceeds B_decl"),
        ),
        ("b_decl", n_i(band.b_decl)),
        (
            "first_window_above_b_decl",
            match first_adv_window {
                Some(w) => n_usize(w),
                None => Value::Null,
            },
        ),
        (
            "first_frame_above_b_decl",
            match first_adv_window {
                Some(w) => n_u((w as u64) * 16),
                None => Value::Null,
            },
        ),
        (
            "per_window_max_q16",
            Value::Array(
                adv_window_max
                    .iter()
                    .map(|v| Value::Number(*v as f64))
                    .collect(),
            ),
        ),
    ]);
    let loc_path = format!("{out_dir}/adversarial-localization.json");
    fs::write(&loc_path, json::to_pretty(&adv_loc).as_bytes())
        .map_err(|e| format!("write adversarial-localization: {e}"))?;

    // ---- D1: determinism of the sampler across two runs ----
    let d1 = match stream_run_b {
        Some(b) => {
            let a_bytes = fs::read(&stream_path).map_err(|e| format!("read {stream_path}: {e}"))?;
            let b_bytes = fs::read(&b).map_err(|e| format!("read {b}: {e}"))?;
            let ha = sha256_hex(&a_bytes);
            let hb = sha256_hex(&b_bytes);
            obj(vec![
                ("run_a_sha256", s(ha.clone())),
                ("run_b_sha256", s(hb.clone())),
                ("identical", Value::Bool(ha == hb)),
            ])
        }
        None => obj(vec![("note", s("no --stream-run-b given"))]),
    };

    // ---- D4: offset-set widening check ----
    let d4: Vec<Value> = rows
        .iter()
        .filter(|r| r.file.contains("offsets-h"))
        .map(|r| {
            obj(vec![
                ("file", s(r.file.clone())),
                ("offsets", s(r.offsets.clone())),
            ])
        })
        .collect();

    let verdicts: Vec<Value> = rows
        .iter()
        .map(|r| {
            obj(vec![
                ("file", s(r.file.clone())),
                ("verdict", s(r.verdict.clone())),
                ("claim", s(r.claim.clone())),
                (
                    "band",
                    match r.band {
                        Some(b) => n_i(b),
                        None => Value::Null,
                    },
                ),
                ("max_abs_deviation_q16", Value::Number(r.max_abs as f64)),
                (
                    "first_divergent_frame",
                    match r.first_divergent_frame {
                        Some(f) => n_u(f),
                        None => Value::Null,
                    },
                ),
                ("offsets", s(r.offsets.clone())),
                ("reverify_verdict", s(r.reverify.clone())),
            ])
        })
        .collect();

    let summary = obj(vec![
        ("schema", s("engine-drift/summary/v0")),
        ("generated_unix", n_u(now_unix())),
        ("verdicts", Value::Array(verdicts)),
        ("d1_determinism", d1),
        ("d4_offset_widening", Value::Array(d4)),
        (
            "d4_note",
            s("the primary model's declared range [-1,1] dominates for all h in {1..4} (set capped at [-1,1]); the wide sweep (declared [-8,8]) is the supplementary control demonstrating actor-clocks widening on REAL logs"),
        ),
        ("adversarial_localization_file", s("adversarial-localization.json")),
        (
            "adversarial_injection",
            obj(vec![
                ("joint", s(inj_joint)),
                ("rotation", s("10 deg about local Z, q' = q * quat(10deg)")),
                ("from_frame", n_i(320)),
                ("reader", s("bevy-headless-0.20.1")),
            ]),
        ),
        (
            "band",
            obj(vec![
                ("b_design", n_i(band.b_design)),
                ("b_decl", n_i(band.b_decl)),
                ("max_abs_deviation_q16", n_i(band.max_abs_deviation_q16)),
            ]),
        ),
        (
            "provenance",
            obj(vec![
                ("reference", s("REAL")),
                ("engine", s("REAL")),
                (
                    "note",
                    s("first REAL cross-stream run of motion-replay-cert 0.1.0 against real engine output"),
                ),
            ]),
        ),
    ]);
    let summary_path = format!("{out_dir}/summary.json");
    fs::write(&summary_path, json::to_pretty(&summary).as_bytes())
        .map_err(|e| format!("write {summary_path}: {e}"))?;

    println!("drift-harness verdicts: wrote {out_dir} verdict files + {summary_path}");
    for r in &rows {
        println!(
            "  {:32} verdict={:24} claim={:16} band={:?} max_abs={} first_div_frame={:?} reverify={}",
            r.file.rsplit('/').next().unwrap_or(&r.file),
            r.verdict,
            r.claim,
            r.band,
            r.max_abs,
            r.first_divergent_frame,
            r.reverify
        );
        println!("      offsets: {}", r.offsets);
    }
    Ok(())
}

// ------------------------------------------------------------------ fingerprints

fn fingerprints_hexmap(m: &BTreeMap<u64, Digest>) -> Value {
    let mut out = BTreeMap::new();
    for (k, d) in m {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut hex = String::with_capacity(64);
        for b in d.iter() {
            hex.push(HEX[(b >> 4) as usize] as char);
            hex.push(HEX[(b & 0xf) as usize] as char);
        }
        out.insert(k.to_string(), Value::String(hex));
    }
    Value::Object(out)
}

/// Emit both readers' per-window increment fingerprints (window 16).
pub fn cmd_fingerprints(args: &[String]) -> Result<(), String> {
    let bvh_path = need(args, "--bvh")?;
    let stream_path = need(args, "--bevy-stream")?;
    let calib_path = need(args, "--calibration")?;
    let out_path = need(args, "--out")?;
    let frames: u64 = need(args, "--frames")?
        .parse()
        .map_err(|_| "bad --frames".to_string())?;

    let calib = load_calibrated(&calib_path)?;
    let bvh = load_bvh(&bvh_path)?;
    let specs = declared_channels(&bvh, &calib);
    let refs = reference_streams(&bvh, &calib, &specs, frames)?;
    let bevy = bevy_streams(&stream_path, &specs)?;
    let (prog_ref, prog_bevy, _stats) = build_program(&refs, &bevy, &specs, frames)?;

    let ra =
        motion_replay_cert::Resolved::new(&prog_ref).map_err(|e| format!("resolve ref: {e:?}"))?;
    let rb = motion_replay_cert::Resolved::new(&prog_bevy)
        .map_err(|e| format!("resolve bevy: {e:?}"))?;
    let wa = ra.windows(16).map_err(|e| format!("windows ref: {e:?}"))?;
    let wb = rb.windows(16).map_err(|e| format!("windows bevy: {e:?}"))?;
    let div = motion_replay_cert::first_divergence(&wa, &wb);

    let doc = obj(vec![
        ("schema", s("engine-drift/fingerprints/v0")),
        ("window_frames", n_i(16)),
        ("frame_count", n_u(frames)),
        ("domain", s("motion-replay-cert/window/v0 (Resolved::windows)")),
        ("reference_reader", s("reference-bvh-canon-0.1.0")),
        ("engine_reader", s("bevy-headless-0.20.1")),
        ("reference_digests", fingerprints_hexmap(&wa)),
        ("bevy_digests", fingerprints_hexmap(&wb)),
        (
            "divergence",
            obj(vec![
                ("identical", Value::Bool(div.identical)),
                ("compared", n_u(div.compared)),
                (
                    "first",
                    match div.first {
                        Some(w) => n_u(w),
                        None => Value::Null,
                    },
                ),
                ("uncompared", n_u(div.uncompared)),
            ]),
        ),
        (
            "note",
            s("window fingerprint = SHA-256 of the whole increment (every channel's value on every frame of the window); a run differing inside a window and back on the boundary value is visible here and invisible to boundary-only checkpoints"),
        ),
    ]);
    fs::write(&out_path, json::to_pretty(&doc).as_bytes())
        .map_err(|e| format!("write {out_path}: {e}"))?;
    println!(
        "drift-harness fingerprints: wrote {out_path} ({} windows, identical={}, first={:?})",
        wa.len(),
        div.identical,
        div.first
    );
    Ok(())
}

/// Dispatch a CLI argument vector. `args[0]` is the program name.
pub fn run_cli(args: &[String]) -> Result<(), String> {
    if args.len() < 2 {
        return Err(
            "usage: drift-harness <measure|declare-band|fingerprints|verdicts> [args]".into(),
        );
    }
    match args[1].as_str() {
        "measure" => cmd_measure(args),
        "declare-band" => cmd_declare_band(args),
        "fingerprints" => cmd_fingerprints(args),
        "verdicts" => cmd_verdicts(args),
        other => Err(format!("unknown subcommand {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_rule_matches_protocol() {
        assert_eq!(B_DESIGN, 16);
        assert_eq!(declare_b_decl(88), Some(128));
        assert_eq!(declare_b_decl(16), Some(16));
        assert_eq!(declare_b_decl(1), Some(1));
        assert_eq!(declare_b_decl(89), Some(128));
        assert_eq!(declare_b_decl(128), Some(128));
        assert_eq!(declare_b_decl(129), Some(256));
        assert_eq!(declare_b_decl(4097), None);
    }

    #[test]
    fn sha256_empty_matches_known_digest() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
