use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PRODUCT_NAME: &str = "EdgeWave";
const COMPANY_NAME: &str = "EdgeWave Contributors";
const FILE_DESCRIPTION: &str = "EdgeWave — Small-footprint Pure-Rust Native Edge Launcher for Windows 11";
const INTERNAL_NAME: &str = "EdgeWave";
const ORIGINAL_FILENAME: &str = "EdgeWave.exe";
const LEGAL_COPYRIGHT: &str = "Copyright (c) 2026 EdgeWave Contributors (MIT)";

const VS_FF_PRERELEASE: u32 = 0x0000_0002;

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const RT_VERSION: u32 = 16;
const LANG_EN_US: u32 = 0x0409;

#[derive(Debug, PartialEq, Eq)]
struct PackageVersion {
    product: String,
    file: String,
    numeric: [u16; 4],
    prerelease: bool,
}

impl PackageVersion {
    fn parse(raw: &str) -> Result<Self, String> {
        if raw.is_empty() {
            return Err("CARGO_PKG_VERSION is empty".to_string());
        }
        let without_build = match raw.split_once('+') {
            Some((left, build)) => {
                if build.is_empty() {
                    return Err(format!("invalid build metadata in version {raw:?}"));
                }
                left
            }
            None => raw,
        };
        let (core, prerelease) = match without_build.split_once('-') {
            Some((core, pre)) => {
                if pre.is_empty() || pre.split('.').any(|part| part.is_empty()) {
                    return Err(format!("invalid prerelease suffix in version {raw:?}"));
                }
                (core, true)
            }
            None => (without_build, false),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() != 3 {
            return Err(format!("version {raw:?} must start with major.minor.patch"));
        }
        let mut numeric = [0u16; 4];
        for (index, part) in parts.iter().enumerate() {
            if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(format!("version component {part:?} is not numeric"));
            }
            numeric[index] = part
                .parse::<u16>()
                .map_err(|_| format!("version component {part:?} exceeds u16"))?;
        }
        Ok(Self {
            product: raw.to_string(),
            file: format!("{}.{}.{}.{}", numeric[0], numeric[1], numeric[2], numeric[3]),
            numeric,
            prerelease,
        })
    }

    fn file_flags(&self) -> u32 {
        if self.prerelease {
            VS_FF_PRERELEASE
        } else {
            0
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/edgewave.ico");
    println!("cargo:rerun-if-changed=assets/edgewave.rc");
    println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let raw_version = env::var("CARGO_PKG_VERSION")
        .unwrap_or_else(|err| panic!("CARGO_PKG_VERSION is unavailable: {err}"));
    let package_version = PackageVersion::parse(&raw_version)
        .unwrap_or_else(|err| panic!("invalid CARGO_PKG_VERSION: {err}"));

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap_or_default());
    let ico_path = manifest_dir.join("assets").join("edgewave.ico");
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let generated_rc = prepare_generated_rc(&manifest_dir, &out_dir, &package_version)
        .unwrap_or_else(|err| panic!("failed to generate Windows resource script: {err}"));

    if target_env == "msvc" {
        if let Some(res_path) = try_compile_with_msvc_rc(&generated_rc, &out_dir) {
            println!("cargo:rustc-link-arg-bins={}", res_path.display());
            return;
        }
    } else if let Some(obj_path) = try_compile_with_windres(&generated_rc, &out_dir) {
        println!("cargo:rustc-link-arg-bins={}", obj_path.display());
        return;
    }

    if target_arch != "x86_64" {
        println!(
            "cargo:warning=No windres/rc found and pure-Rust COFF emitter only targets x86_64; skipping Windows resources"
        );
        return;
    }

    match emit_coff_resource(&ico_path, &out_dir, &package_version) {
        Ok(obj_path) => println!("cargo:rustc-link-arg-bins={}", obj_path.display()),
        Err(err) => panic!("failed to embed Windows icon/version resource: {err}"),
    }
}

fn prepare_generated_rc(
    manifest_dir: &Path,
    out_dir: &Path,
    version: &PackageVersion,
) -> Result<PathBuf, String> {
    let rc_path = manifest_dir.join("assets").join("edgewave.rc");
    let template = fs::read_to_string(&rc_path)
        .map_err(|err| format!("read RC template {} failed: {err}", rc_path.display()))?;
    let ico_src = manifest_dir.join("assets").join("edgewave.ico");
    let ico_dst = out_dir.join("edgewave.ico");
    fs::copy(&ico_src, &ico_dst).map_err(|err| {
        format!(
            "copy icon {} to {} failed: {err}",
            ico_src.display(),
            ico_dst.display()
        )
    })?;
    let comma_version = format!(
        "{},{},{},{}",
        version.numeric[0], version.numeric[1], version.numeric[2], version.numeric[3]
    );
    let flags = if version.prerelease { "0x2L" } else { "0x0L" };
    let generated = template
        .replace("@FILEVERSION_COMMA@", &comma_version)
        .replace("@FILEFLAGS@", flags)
        .replace("@FILEVERSION@", &version.file)
        .replace("@PRODUCTVERSION@", &version.product);
    let generated_path = out_dir.join("edgewave.generated.rc");
    fs::write(&generated_path, generated)
        .map_err(|err| format!("write generated RC {} failed: {err}", generated_path.display()))?;
    Ok(generated_path)
}

fn try_compile_with_windres(rc_path: &Path, out_dir: &Path) -> Option<PathBuf> {
    let out_obj = out_dir.join("edgewave_res.o");
    let candidates = ["windres", "x86_64-w64-mingw32-windres", "llvm-windres"];
    for tool in candidates {
        let status = Command::new(tool)
            .args(["-c", "65001", "-O", "coff", "-i"])
            .arg(rc_path)
            .arg("-o")
            .arg(&out_obj)
            .status();
        if matches!(status, Ok(s) if s.success()) && out_obj.exists() {
            return Some(out_obj);
        }
    }
    None
}

fn try_compile_with_msvc_rc(rc_path: &Path, out_dir: &Path) -> Option<PathBuf> {
    let out_res = out_dir.join("edgewave_res.res");
    let status = Command::new("rc")
        .args(["/nologo", "/c65001", "/fo"])
        .arg(&out_res)
        .arg(rc_path)
        .status();
    if matches!(status, Ok(s) if s.success()) && out_res.exists() {
        Some(out_res)
    } else {
        None
    }
}

struct IcoFrame {
    width: u8,
    height: u8,
    color_count: u8,
    reserved: u8,
    planes: u16,
    bit_count: u16,
    data: Vec<u8>,
}

fn parse_ico(bytes: &[u8]) -> Result<Vec<IcoFrame>, String> {
    if bytes.len() < 6 {
        return Err("ico header truncated".to_string());
    }
    let reserved = read_u16(bytes, 0)?;
    let kind = read_u16(bytes, 2)?;
    let count = read_u16(bytes, 4)? as usize;
    if reserved != 0 || kind != 1 || count == 0 {
        return Err("invalid ico header".to_string());
    }
    let mut frames = Vec::with_capacity(count);
    for i in 0..count {
        let base = 6 + i * 16;
        if base + 16 > bytes.len() {
            return Err("ico directory entry truncated".to_string());
        }
        let size = read_u32(bytes, base + 8)? as usize;
        let offset = read_u32(bytes, base + 12)? as usize;
        if offset.checked_add(size).is_none_or(|end| end > bytes.len()) {
            return Err("ico frame out of bounds".to_string());
        }
        frames.push(IcoFrame {
            width: bytes[base],
            height: bytes[base + 1],
            color_count: bytes[base + 2],
            reserved: bytes[base + 3],
            planes: read_u16(bytes, base + 4)?,
            bit_count: read_u16(bytes, base + 6)?,
            data: bytes[offset..offset + size].to_vec(),
        });
    }
    Ok(frames)
}

fn build_group_icon(frames: &[IcoFrame]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + frames.len() * 14);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(frames.len() as u16).to_le_bytes());
    for (idx, frame) in frames.iter().enumerate() {
        out.push(frame.width);
        out.push(frame.height);
        out.push(frame.color_count);
        out.push(frame.reserved);
        out.extend_from_slice(&frame.planes.to_le_bytes());
        out.extend_from_slice(&frame.bit_count.to_le_bytes());
        out.extend_from_slice(&(frame.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&((idx + 1) as u16).to_le_bytes());
    }
    out
}

fn utf16_nul(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity((s.len() + 1) * 2);
    for unit in s.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn pad4(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

fn pad8(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(8) {
        buf.push(0);
    }
}

fn build_version_block(key: &str, value_bytes: &[u8], value_len_field: u16, kind: u16, children: &[Vec<u8>]) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(&0u16.to_le_bytes()); // wLength placeholder
    buf.extend_from_slice(&value_len_field.to_le_bytes());
    buf.extend_from_slice(&kind.to_le_bytes());
    buf.extend_from_slice(&utf16_nul(key));
    pad4(&mut buf);
    if !value_bytes.is_empty() {
        buf.extend_from_slice(value_bytes);
    }
    for child in children {
        pad4(&mut buf);
        buf.extend_from_slice(child);
    }
    let len = buf.len() as u16;
    buf[0..2].copy_from_slice(&len.to_le_bytes());
    buf
}

fn build_version_info(version: &PackageVersion) -> Vec<u8> {
    let mut fixed = Vec::with_capacity(52);
    let numeric = version.numeric;
    let fms = ((numeric[0] as u32) << 16) | numeric[1] as u32;
    let fls = ((numeric[2] as u32) << 16) | numeric[3] as u32;
    let pms = ((numeric[0] as u32) << 16) | numeric[1] as u32;
    let pls = ((numeric[2] as u32) << 16) | numeric[3] as u32;
    for word in [
        0xFEEF_04BDu32,
        0x0001_0000,
        fms,
        fls,
        pms,
        pls,
        0x0000_003F,
        version.file_flags(),
        0x0004_0004,
        0x0000_0001,
        0,
        0,
        0,
    ] {
        fixed.extend_from_slice(&word.to_le_bytes());
    }

    let entries = [
        ("CompanyName", COMPANY_NAME),
        ("FileDescription", FILE_DESCRIPTION),
        ("FileVersion", version.file.as_str()),
        ("InternalName", INTERNAL_NAME),
        ("LegalCopyright", LEGAL_COPYRIGHT),
        ("OriginalFilename", ORIGINAL_FILENAME),
        ("ProductName", PRODUCT_NAME),
        ("ProductVersion", version.product.as_str()),
    ];
    let str_children: Vec<Vec<u8>> = entries
        .iter()
        .map(|(k, v)| {
            let vb = utf16_nul(v);
            let vunits = (vb.len() / 2) as u16;
            build_version_block(k, &vb, vunits, 1, &[])
        })
        .collect();
    let table = build_version_block("040904b0", &[], 0, 1, &str_children);
    let sfi = build_version_block("StringFileInfo", &[], 0, 1, &[table]);

    let mut translation = Vec::with_capacity(4);
    translation.extend_from_slice(&0x0409u16.to_le_bytes());
    translation.extend_from_slice(&1200u16.to_le_bytes());
    let var = build_version_block("Translation", &translation, 4, 0, &[]);
    let vfi = build_version_block("VarFileInfo", &[], 0, 1, &[var]);

    build_version_block("VS_VERSION_INFO", &fixed, 52, 0, &[sfi, vfi])
}

struct ResourceTypeGroup<'a> {
    type_id: u32,
    items: Vec<(u32, &'a [u8])>, // (resource_id, blob) sorted ascending by resource_id
}

fn push_dir_header(buf: &mut Vec<u8>, id_entries: u16) {
    buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    buf.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp (deterministic)
    buf.extend_from_slice(&0u16.to_le_bytes()); // MajorVersion
    buf.extend_from_slice(&0u16.to_le_bytes()); // MinorVersion
    buf.extend_from_slice(&0u16.to_le_bytes()); // NumberOfNamedEntries
    buf.extend_from_slice(&id_entries.to_le_bytes());
}

fn emit_coff_resource(
    ico_path: &Path,
    out_dir: &Path,
    version: &PackageVersion,
) -> Result<PathBuf, String> {
    let ico_bytes = fs::read(ico_path).map_err(|e| format!("read ico failed: {e}"))?;
    let frames = parse_ico(&ico_bytes)?;
    let group_icon = build_group_icon(&frames);
    let version_info = build_version_info(version);

    let icon_items: Vec<(u32, &[u8])> = frames
        .iter()
        .enumerate()
        .map(|(idx, f)| ((idx + 1) as u32, f.data.as_slice()))
        .collect();
    // IDs MUST stay strictly sorted ascending for Windows binary search.
    let groups = [
        ResourceTypeGroup {
            type_id: RT_ICON,
            items: icon_items,
        },
        ResourceTypeGroup {
            type_id: RT_GROUP_ICON,
            items: vec![(1, group_icon.as_slice())],
        },
        ResourceTypeGroup {
            type_id: RT_VERSION,
            items: vec![(1, version_info.as_slice())],
        },
    ];

    let mut rsrc = Vec::new();
    let root_entries_pos = 16;
    push_dir_header(&mut rsrc, groups.len() as u16);
    rsrc.resize(root_entries_pos + groups.len() * 8, 0);

    let mut l2_entry_positions = Vec::new();
    for (gi, group) in groups.iter().enumerate() {
        let l2_off = rsrc.len() as u32;
        write_u32(&mut rsrc, root_entries_pos + gi * 8, group.type_id);
        write_u32(&mut rsrc, root_entries_pos + gi * 8 + 4, 0x8000_0000 | l2_off);
        let entries_pos = rsrc.len() + 16;
        push_dir_header(&mut rsrc, group.items.len() as u16);
        rsrc.resize(entries_pos + group.items.len() * 8, 0);
        for (ii, (res_id, blob)) in group.items.iter().enumerate() {
            l2_entry_positions.push((entries_pos + ii * 8, *res_id, *blob));
        }
    }

    let mut data_entries = Vec::with_capacity(l2_entry_positions.len());
    for (l2_pos, res_id, blob) in l2_entry_positions {
        let l3_off = rsrc.len() as u32;
        write_u32(&mut rsrc, l2_pos, res_id);
        write_u32(&mut rsrc, l2_pos + 4, 0x8000_0000 | l3_off);
        let l3_entries_pos = rsrc.len() + 16;
        push_dir_header(&mut rsrc, 1);
        rsrc.resize(l3_entries_pos + 8, 0);
        data_entries.push((l3_entries_pos, blob));
    }

    let mut data_entry_offsets = Vec::with_capacity(data_entries.len());
    for (l3_pos, blob) in data_entries {
        let de_off = rsrc.len() as u32;
        write_u32(&mut rsrc, l3_pos, LANG_EN_US);
        write_u32(&mut rsrc, l3_pos + 4, de_off);
        rsrc.extend_from_slice(&[0u8; 16]);
        data_entry_offsets.push((de_off as usize, blob));
    }

    let mut relocs = Vec::with_capacity(data_entry_offsets.len());
    for (de_off, blob) in data_entry_offsets {
        pad8(&mut rsrc);
        let blob_off = rsrc.len() as u32;
        rsrc.extend_from_slice(blob);
        write_u32(&mut rsrc, de_off, blob_off);
        write_u32(&mut rsrc, de_off + 4, blob.len() as u32);
        relocs.push(de_off as u32);
    }
    pad4(&mut rsrc);

    let rsrc_ptr = 20u32 + 40u32;
    let reloc_ptr = rsrc_ptr + rsrc.len() as u32;
    let sym_ptr = reloc_ptr + (relocs.len() as u32) * 10;

    let mut obj = Vec::with_capacity(sym_ptr as usize + 18 + 4);
    // IMAGE_FILE_HEADER (AMD64, 1 section, deterministic timestamp 0)
    obj.extend_from_slice(&0x8664u16.to_le_bytes());
    obj.extend_from_slice(&1u16.to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&sym_ptr.to_le_bytes());
    obj.extend_from_slice(&1u32.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    // IMAGE_SECTION_HEADER (.rsrc)
    obj.extend_from_slice(b".rsrc\0\0\0");
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&(rsrc.len() as u32).to_le_bytes());
    obj.extend_from_slice(&rsrc_ptr.to_le_bytes());
    obj.extend_from_slice(&reloc_ptr.to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&(relocs.len() as u16).to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.extend_from_slice(&0x4000_0040u32.to_le_bytes());
    // Section bytes, IMAGE_RELOCATION (IMAGE_REL_AMD64_ADDR32NB = 3), symbol, string table
    obj.extend_from_slice(&rsrc);
    for va in relocs {
        obj.extend_from_slice(&va.to_le_bytes());
        obj.extend_from_slice(&0u32.to_le_bytes());
        obj.extend_from_slice(&3u16.to_le_bytes());
    }
    obj.extend_from_slice(b".rsrc\0\0\0");
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&1i16.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.push(3); // IMAGE_SYM_CLASS_STATIC
    obj.push(0); // NumberOfAuxSymbols
    obj.extend_from_slice(&4u32.to_le_bytes()); // Empty string table

    let out_obj = out_dir.join("edgewave_res.o");
    fs::write(&out_obj, obj).map_err(|e| format!("write resource object failed: {e}"))?;
    Ok(out_obj)
}

fn read_u16(bytes: &[u8], off: usize) -> Result<u16, String> {
    let s = bytes
        .get(off..off + 2)
        .ok_or_else(|| "unexpected eof reading u16".to_string())?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32(bytes: &[u8], off: usize) -> Result<u32, String> {
    let s = bytes
        .get(off..off + 4)
        .ok_or_else(|| "unexpected eof reading u32".to_string())?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn write_u32(bytes: &mut [u8], off: usize, val: u32) {
    bytes[off..off + 4].copy_from_slice(&val.to_le_bytes());
}
