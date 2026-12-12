use anyhow::{Context, Result, bail};
use png::{BitDepth, ColorType, Decoder, Transformations};
use roxmltree::Document;
use std::{
    ffi::{CStr, CString},
    fs::File,
    io::BufReader,
    mem::MaybeUninit,
    os::raw::{c_char, c_int, c_void},
    path::PathBuf,
    ptr,
};

const LUT_SIZE: usize = 17;
const LUT_ENTRIES: usize = LUT_SIZE * LUT_SIZE * LUT_SIZE;
const USAGE: &str = "Usage: magicbookartd drm-direct-test --lut <path-to-xml> (--lut-only | --image <path-to-png> --mode {original,corrected})";

const DRM_MODE_OBJECT_PLANE: u32 = 0xeeee_eeee;
const DRM_MODE_OBJECT_COLOROP: u32 = 0xfafa_fafa;
const DRM_MODE_CONNECTOR_EDP: u32 = 14;
const DRM_PLANE_TYPE_PRIMARY: u64 = 1;
const DRM_COLOROP_3D_LUT: u64 = 4;
const DRM_CLIENT_CAP_ATOMIC: u64 = 3;
const DRM_CLIENT_CAP_PLANE_COLOR_PIPELINE: u64 = 7;
const DRM_MODE_ATOMIC_TEST_ONLY: u32 = 0x0100;
const DRM_MODE_ATOMIC_ALLOW_MODESET: u32 = 0x0400;
const DRM_FORMAT_XRGB8888: u32 = u32::from_le_bytes(*b"XR24");

#[repr(C)]
struct DrmVersion {
    version_major: c_int,
    version_minor: c_int,
    version_patchlevel: c_int,
    name_len: c_int,
    name: *mut c_char,
    date_len: c_int,
    date: *mut c_char,
    desc_len: c_int,
    desc: *mut c_char,
}

#[repr(C)]
struct DrmModeRes {
    count_fbs: c_int,
    fbs: *mut u32,
    count_crtcs: c_int,
    crtcs: *mut u32,
    count_connectors: c_int,
    connectors: *mut u32,
    count_encoders: c_int,
    encoders: *mut u32,
    min_width: u32,
    max_width: u32,
    min_height: u32,
    max_height: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct DrmModeModeInfo {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    mode_type: u32,
    name: [c_char; 32],
}

#[repr(C)]
struct DrmModeConnector {
    connector_id: u32,
    encoder_id: u32,
    connector_type: u32,
    connector_type_id: u32,
    connection: c_int,
    mm_width: u32,
    mm_height: u32,
    subpixel: c_int,
    count_modes: c_int,
    modes: *mut DrmModeModeInfo,
    count_props: c_int,
    props: *mut u32,
    prop_values: *mut u64,
    count_encoders: c_int,
    encoders: *mut u32,
}

#[repr(C)]
struct DrmModeEncoder {
    encoder_id: u32,
    encoder_type: u32,
    crtc_id: u32,
    possible_crtcs: u32,
    possible_clones: u32,
}

#[repr(C)]
struct DrmModeCrtc {
    crtc_id: u32,
    buffer_id: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    mode_valid: c_int,
    mode: DrmModeModeInfo,
    gamma_size: c_int,
}

#[repr(C)]
struct DrmModePlaneRes {
    count_planes: u32,
    planes: *mut u32,
}

#[repr(C)]
struct DrmModePlane {
    count_formats: u32,
    formats: *mut u32,
    plane_id: u32,
    crtc_id: u32,
    fb_id: u32,
    crtc_x: u32,
    crtc_y: u32,
    x: u32,
    y: u32,
    possible_crtcs: u32,
    gamma_size: u32,
}

#[repr(C)]
struct DrmModeObjectProperties {
    count_props: u32,
    props: *mut u32,
    prop_values: *mut u64,
}

#[repr(C)]
struct DrmModePropertyEnum {
    value: u64,
    name: [c_char; 32],
}

#[repr(C)]
struct DrmModeProperty {
    prop_id: u32,
    flags: u32,
    name: [c_char; 32],
    count_values: c_int,
    values: *mut u64,
    count_enums: c_int,
    enums: *mut DrmModePropertyEnum,
    count_blobs: c_int,
    blob_ids: *mut u32,
}

#[repr(C)]
struct DrmModeAtomicReq {
    _private: [u8; 0],
}

#[link(name = "drm")]
unsafe extern "C" {
    fn drmGetVersion(fd: c_int) -> *mut DrmVersion;
    fn drmFreeVersion(version: *mut DrmVersion);
    fn drmSetClientCap(fd: c_int, capability: u64, value: u64) -> c_int;
    fn drmIsMaster(fd: c_int) -> c_int;
    fn drmSetMaster(fd: c_int) -> c_int;
    fn drmDropMaster(fd: c_int) -> c_int;

    fn drmModeGetResources(fd: c_int) -> *mut DrmModeRes;
    fn drmModeFreeResources(resources: *mut DrmModeRes);
    fn drmModeGetConnector(fd: c_int, connector_id: u32) -> *mut DrmModeConnector;
    fn drmModeFreeConnector(connector: *mut DrmModeConnector);
    fn drmModeGetEncoder(fd: c_int, encoder_id: u32) -> *mut DrmModeEncoder;
    fn drmModeFreeEncoder(encoder: *mut DrmModeEncoder);
    fn drmModeGetCrtc(fd: c_int, crtc_id: u32) -> *mut DrmModeCrtc;
    fn drmModeFreeCrtc(crtc: *mut DrmModeCrtc);
    fn drmModeGetPlaneResources(fd: c_int) -> *mut DrmModePlaneRes;
    fn drmModeFreePlaneResources(resources: *mut DrmModePlaneRes);
    fn drmModeGetPlane(fd: c_int, plane_id: u32) -> *mut DrmModePlane;
    fn drmModeFreePlane(plane: *mut DrmModePlane);
    fn drmModeObjectGetProperties(
        fd: c_int,
        object_id: u32,
        object_type: u32,
    ) -> *mut DrmModeObjectProperties;
    fn drmModeFreeObjectProperties(properties: *mut DrmModeObjectProperties);
    fn drmModeGetProperty(fd: c_int, property_id: u32) -> *mut DrmModeProperty;
    fn drmModeFreeProperty(property: *mut DrmModeProperty);

    fn drmModeCreateDumbBuffer(
        fd: c_int,
        width: u32,
        height: u32,
        bpp: u32,
        flags: u32,
        handle: *mut u32,
        pitch: *mut u32,
        size: *mut u64,
    ) -> c_int;
    fn drmModeMapDumbBuffer(fd: c_int, handle: u32, offset: *mut u64) -> c_int;
    fn drmModeDestroyDumbBuffer(fd: c_int, handle: u32) -> c_int;
    fn drmModeAddFB2(
        fd: c_int,
        width: u32,
        height: u32,
        pixel_format: u32,
        handles: *const u32,
        pitches: *const u32,
        offsets: *const u32,
        buffer_id: *mut u32,
        flags: u32,
    ) -> c_int;
    fn drmModeRmFB(fd: c_int, buffer_id: u32) -> c_int;

    fn drmModeCreatePropertyBlob(
        fd: c_int,
        data: *const c_void,
        size: usize,
        blob_id: *mut u32,
    ) -> c_int;
    fn drmModeDestroyPropertyBlob(fd: c_int, blob_id: u32) -> c_int;
    fn drmModeAtomicAlloc() -> *mut DrmModeAtomicReq;
    fn drmModeAtomicFree(request: *mut DrmModeAtomicReq);
    fn drmModeAtomicAddProperty(
        request: *mut DrmModeAtomicReq,
        object_id: u32,
        property_id: u32,
        value: u64,
    ) -> c_int;
    fn drmModeAtomicCommit(
        fd: c_int,
        request: *const DrmModeAtomicReq,
        flags: u32,
        user_data: *mut c_void,
    ) -> c_int;
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DisplayMode {
    Original,
    Corrected,
}

struct Arguments {
    lut: PathBuf,
    action: TestAction,
}

enum TestAction {
    LutOnly,
    ShowImage { path: PathBuf, mode: DisplayMode },
}

#[derive(Clone)]
struct Property {
    id: u32,
    value: u64,
    enums: Vec<(u64, String)>,
}

struct Display {
    fd: c_int,
    crtc_id: u32,
    mode: DrmModeModeInfo,
    master: bool,
}

impl Drop for Display {
    fn drop(&mut self) {
        unsafe {
            if self.master {
                drmDropMaster(self.fd);
            }
            libc::close(self.fd);
        }
    }
}

struct DumbBuffer {
    fd: c_int,
    handle: u32,
    pitch: u32,
    size: u64,
    mapping: *mut c_void,
    framebuffer_id: u32,
}

impl Drop for DumbBuffer {
    fn drop(&mut self) {
        unsafe {
            if self.framebuffer_id != 0 {
                drmModeRmFB(self.fd, self.framebuffer_id);
            }
            if !self.mapping.is_null() {
                libc::munmap(self.mapping, self.size as usize);
            }
            if self.handle != 0 {
                drmModeDestroyDumbBuffer(self.fd, self.handle);
            }
        }
    }
}

struct PropertyBlob {
    fd: c_int,
    id: u32,
}

struct RawTerminal {
    original: libc::termios,
}

impl Drop for PropertyBlob {
    fn drop(&mut self) {
        unsafe {
            if self.id != 0 {
                drmModeDestroyPropertyBlob(self.fd, self.id);
            }
        }
    }
}

impl RawTerminal {
    fn new() -> Result<Self> {
        if unsafe { libc::isatty(libc::STDIN_FILENO) } != 1 {
            bail!("run drm-direct-test from a TTY so you can exit with q, Esc, or Ctrl+C");
        }

        let mut original = MaybeUninit::<libc::termios>::uninit();
        if unsafe { libc::tcgetattr(libc::STDIN_FILENO, original.as_mut_ptr()) } != 0 {
            return Err(c_error("read TTY settings"));
        }
        let original = unsafe { original.assume_init() };
        let mut raw = original;
        raw.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG);
        raw.c_cc[libc::VMIN] = 1;
        raw.c_cc[libc::VTIME] = 0;
        if unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw) } != 0 {
            return Err(c_error("set TTY input mode"));
        }

        Ok(Self { original })
    }

    fn wait(&self) -> Result<()> {
        eprintln!("Displaying test image. Press q, Esc, or Ctrl+C to restore the display.");
        loop {
            let mut byte = 0u8;
            let count = unsafe { libc::read(libc::STDIN_FILENO, (&mut byte as *mut u8).cast(), 1) };
            if count < 0 {
                return Err(c_error("read TTY input"));
            }
            if count == 0 {
                bail!("TTY input closed before the display test ended");
            }
            if matches!(byte, b'q' | b'Q' | 3 | 0x1b | b'\n' | b'\r') {
                return Ok(());
            }
        }
    }
}

impl Drop for RawTerminal {
    fn drop(&mut self) {
        unsafe {
            libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &self.original);
        }
    }
}

struct PlaneState {
    plane_id: u32,
    properties: Vec<(String, u32, u64)>,
    color_pipeline: Property,
    lut_data: Property,
    lut_bypass: Property,
    lut_id: u32,
    lut_size: u64,
    corrected_pipeline_id: u64,
}

fn parse_arguments(args: &[String]) -> Result<Arguments> {
    let mut lut = None;
    let mut image = None;
    let mut mode = None;
    let mut lut_only = false;
    let mut index = 0;

    while index < args.len() {
        let option = args[index].as_str();
        index += 1;
        if option == "--lut-only" {
            if lut_only {
                bail!("duplicate option {option}\n{USAGE}");
            }
            lut_only = true;
            continue;
        }
        let value = args
            .get(index)
            .with_context(|| format!("missing value after {option}\n{USAGE}"))?;
        index += 1;

        match option {
            "--lut" if lut.is_none() => lut = Some(PathBuf::from(value)),
            "--image" if image.is_none() => image = Some(PathBuf::from(value)),
            "--mode" if mode.is_none() => {
                mode = Some(match value.as_str() {
                    "original" => DisplayMode::Original,
                    "corrected" => DisplayMode::Corrected,
                    _ => bail!("--mode must be original or corrected\n{USAGE}"),
                });
            }
            "--lut" | "--image" | "--mode" => bail!("duplicate option {option}\n{USAGE}"),
            _ => bail!("unknown option {option}\n{USAGE}"),
        }
    }

    let lut = lut.with_context(|| format!("missing --lut\n{USAGE}"))?;
    let action = if lut_only {
        if image.is_some() || mode == Some(DisplayMode::Original) {
            bail!("--lut-only cannot be used with --image or --mode original\n{USAGE}");
        }
        TestAction::LutOnly
    } else {
        TestAction::ShowImage {
            path: image.with_context(|| format!("missing --image\n{USAGE}"))?,
            mode: mode.with_context(|| format!("missing --mode\n{USAGE}"))?,
        }
    };
    Ok(Arguments { lut, action })
}

fn feature_text<'a>(document: &'a Document<'a>, name: &str) -> Result<&'a str> {
    let root = document.root_element();
    if !root.has_tag_name("DisplayEngineConfig") {
        bail!("unexpected XML root element {:?}", root.tag_name().name());
    }

    root.children()
        .find(|node| node.has_tag_name(name))
        .and_then(|node| node.text())
        .with_context(|| format!("XML is missing {name}"))
}

fn parse_lut_values(xml: &str) -> Result<Vec<u16>> {
    let document = Document::parse(xml).context("parse calibration XML")?;
    let feature = feature_text(&document, "GMP_Feature")?;
    let values = feature
        .split(|character: char| character == ',' || character.is_ascii_whitespace())
        .filter(|token| !token.is_empty())
        .map(|token| {
            let value: u16 = token
                .parse()
                .with_context(|| format!("parse GMP_Feature value {token:?}"))?;
            if value > 4095 {
                bail!("GMP_Feature value {value} is outside 0..=4095");
            }
            Ok(value)
        })
        .collect::<Result<Vec<_>>>()?;

    if values.len() != LUT_ENTRIES * 3 {
        bail!(
            "GMP_Feature has {} channel values, expected {}",
            values.len(),
            LUT_ENTRIES * 3
        );
    }

    let checksum = values
        .iter()
        .fold(0u8, |checksum, value| checksum ^ (*value as u8));
    let expected: u8 = feature_text(&document, "BCC_Feature")?
        .trim()
        .parse()
        .context("parse BCC_Feature")?;
    if checksum != expected {
        bail!("BCC_Feature mismatch: XML has {expected}, calculated {checksum}");
    }

    Ok(values)
}

fn encode_lut(values: &[u16]) -> Result<Vec<u32>> {
    if values.len() != LUT_ENTRIES * 3 {
        bail!("invalid RGB LUT length {}", values.len());
    }

    let mut lut = vec![0; LUT_ENTRIES * 4];
    for blue in 0..LUT_SIZE {
        for green in 0..LUT_SIZE {
            for red in 0..LUT_SIZE {
                let honor_index = (red * LUT_SIZE + green) * LUT_SIZE + blue;
                for channel in 0..3 {
                    let value = u64::from(values[honor_index * 3 + channel]);
                    lut[honor_index * 4 + channel] =
                        ((value * u64::from(u32::MAX) + 2047) / 4095) as u32;
                }
            }
        }
    }

    Ok(lut)
}

fn load_lut(path: &PathBuf) -> Result<Vec<u32>> {
    let xml = std::fs::read_to_string(path)
        .with_context(|| format!("read calibration XML {}", path.display()))?;
    encode_lut(&parse_lut_values(&xml)?)
}

fn load_png(path: &PathBuf) -> Result<(Vec<u8>, u32, u32)> {
    let file = File::open(path).with_context(|| format!("open PNG {}", path.display()))?;
    let mut decoder = Decoder::new(BufReader::new(file));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .with_context(|| format!("read PNG header {}", path.display()))?;
    let width = reader.info().width;
    let height = reader.info().height;
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 100_000_000 {
        bail!("PNG dimensions {width}x{height} are invalid or too large");
    }

    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buffer)
        .with_context(|| format!("decode PNG {}", path.display()))?;
    if info.bit_depth != BitDepth::Eight {
        bail!("PNG decoder did not produce 8-bit samples");
    }

    let source = &buffer[..info.buffer_size()];
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    match info.color_type {
        ColorType::Rgba => rgba.extend_from_slice(source),
        ColorType::Rgb => {
            for pixel in source.chunks(3) {
                if pixel.len() != 3 {
                    bail!("decoded PNG has an incomplete RGB pixel");
                }
                rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
            }
        }
        ColorType::GrayscaleAlpha => {
            for pixel in source.chunks(2) {
                if pixel.len() != 2 {
                    bail!("decoded PNG has an incomplete grayscale-alpha pixel");
                }
                rgba.extend_from_slice(&[pixel[0], pixel[0], pixel[0], pixel[1]]);
            }
        }
        ColorType::Grayscale => {
            for value in source {
                rgba.extend_from_slice(&[*value, *value, *value, 255]);
            }
        }
        ColorType::Indexed => bail!("PNG palette was not expanded by the decoder"),
    }

    Ok((rgba, width, height))
}

fn c_error(context: &str) -> anyhow::Error {
    anyhow::anyhow!("{context}: {}", std::io::Error::last_os_error())
}

fn fixed_string(value: &[c_char]) -> String {
    unsafe { CStr::from_ptr(value.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn get_property(fd: c_int, object_id: u32, object_type: u32, name: &str) -> Result<Property> {
    let properties = unsafe { drmModeObjectGetProperties(fd, object_id, object_type) };
    if properties.is_null() {
        return Err(c_error(&format!("read properties for object {object_id}")));
    }

    let properties_ref = unsafe { &*properties };
    let mut found = None;
    for index in 0..properties_ref.count_props as usize {
        let property_id = unsafe { *properties_ref.props.add(index) };
        let value = unsafe { *properties_ref.prop_values.add(index) };
        let property = unsafe { drmModeGetProperty(fd, property_id) };
        if property.is_null() {
            continue;
        }

        let property_ref = unsafe { &*property };
        if fixed_string(&property_ref.name) == name {
            let mut enums = Vec::new();
            for enum_index in 0..property_ref.count_enums.max(0) as usize {
                let item = unsafe { &*property_ref.enums.add(enum_index) };
                enums.push((item.value, fixed_string(&item.name)));
            }
            found = Some(Property {
                id: property_id,
                value,
                enums,
            });
            unsafe { drmModeFreeProperty(property) };
            break;
        }

        unsafe { drmModeFreeProperty(property) };
    }

    unsafe { drmModeFreeObjectProperties(properties) };
    found.with_context(|| format!("object {object_id} has no {name} property"))
}

fn open_i915_edp() -> Result<Display> {
    let mut last_error = None;

    for card in 0..16 {
        let path = CString::new(format!("/dev/dri/card{card}"))?;
        let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
        if fd < 0 {
            continue;
        }

        let version = unsafe { drmGetVersion(fd) };
        if version.is_null() {
            unsafe { libc::close(fd) };
            continue;
        }
        if unsafe { (*version).name.is_null() } {
            unsafe {
                drmFreeVersion(version);
                libc::close(fd);
            }
            continue;
        }
        let driver = unsafe {
            CStr::from_ptr((*version).name)
                .to_string_lossy()
                .into_owned()
        };
        unsafe { drmFreeVersion(version) };
        if driver != "i915" {
            unsafe { libc::close(fd) };
            continue;
        }

        let resources = unsafe { drmModeGetResources(fd) };
        if resources.is_null() {
            last_error = Some(c_error(&format!("read DRM resources from card{card}")));
            unsafe { libc::close(fd) };
            continue;
        }

        let resources_ref = unsafe { &*resources };
        let mut active_display = None;
        for index in 0..resources_ref.count_connectors.max(0) as usize {
            let connector_id = unsafe { *resources_ref.connectors.add(index) };
            let connector = unsafe { drmModeGetConnector(fd, connector_id) };
            if connector.is_null() {
                continue;
            }

            let connector_ref = unsafe { &*connector };
            if connector_ref.connector_type == DRM_MODE_CONNECTOR_EDP
                && connector_ref.connection == 1
                && connector_ref.encoder_id != 0
            {
                let encoder = unsafe { drmModeGetEncoder(fd, connector_ref.encoder_id) };
                if !encoder.is_null() {
                    let crtc_id = unsafe { (*encoder).crtc_id };
                    unsafe { drmModeFreeEncoder(encoder) };
                    if crtc_id != 0 {
                        let crtc = unsafe { drmModeGetCrtc(fd, crtc_id) };
                        if !crtc.is_null() {
                            let crtc_ref = unsafe { &*crtc };
                            if crtc_ref.mode_valid != 0 && crtc_ref.buffer_id != 0 {
                                active_display = Some((crtc_id, crtc_ref.mode));
                            }
                            unsafe { drmModeFreeCrtc(crtc) };
                        }
                    }
                }
            }

            unsafe { drmModeFreeConnector(connector) };
            if active_display.is_some() {
                break;
            }
        }

        unsafe { drmModeFreeResources(resources) };
        let Some((crtc_id, mode)) = active_display else {
            unsafe { libc::close(fd) };
            continue;
        };

        let mut capabilities_ok = true;
        for (capability, value) in [
            (DRM_CLIENT_CAP_ATOMIC, 1),
            (DRM_CLIENT_CAP_PLANE_COLOR_PIPELINE, 1),
        ] {
            if unsafe { drmSetClientCap(fd, capability, value) } != 0 {
                last_error = Some(c_error("enable DRM atomic color-pipeline capabilities"));
                capabilities_ok = false;
                break;
            }
        }
        if !capabilities_ok {
            unsafe { libc::close(fd) };
            continue;
        }

        let master = unsafe { drmIsMaster(fd) } == 1 || unsafe { drmSetMaster(fd) } == 0;
        if !master {
            last_error = Some(anyhow::anyhow!(
                "cannot acquire DRM master on card{card}; stop GDM and run from a TTY"
            ));
            unsafe { libc::close(fd) };
            continue;
        }

        return Ok(Display {
            fd,
            crtc_id,
            mode,
            master: true,
        });
    }

    Err(last_error.unwrap_or_else(|| {
        anyhow::anyhow!("no active i915 eDP output found; leave the internal display enabled")
    }))
}

fn find_3d_lut(fd: c_int, first: u32) -> Result<(u32, Property, Property, u64)> {
    let mut colorop_id = first;
    for _ in 0..8 {
        if colorop_id == 0 {
            break;
        }
        let kind = get_property(fd, colorop_id, DRM_MODE_OBJECT_COLOROP, "TYPE")?;
        let next = get_property(fd, colorop_id, DRM_MODE_OBJECT_COLOROP, "NEXT")?;
        if kind.value == DRM_COLOROP_3D_LUT {
            let size = get_property(fd, colorop_id, DRM_MODE_OBJECT_COLOROP, "SIZE")?;
            let data = get_property(fd, colorop_id, DRM_MODE_OBJECT_COLOROP, "DATA")?;
            let bypass = get_property(fd, colorop_id, DRM_MODE_OBJECT_COLOROP, "BYPASS")?;
            if size.value != LUT_SIZE as u64 {
                bail!("3D LUT colorop size is {}, expected {LUT_SIZE}", size.value);
            }
            return Ok((colorop_id, data, bypass, size.value));
        }
        colorop_id = next.value as u32;
    }

    bail!("pipeline starting at colorop {first} has no 3D LUT")
}

fn find_plane(fd: c_int, crtc_id: u32) -> Result<PlaneState> {
    let resources = unsafe { drmModeGetPlaneResources(fd) };
    if resources.is_null() {
        return Err(c_error("read DRM plane resources"));
    }

    let resources_ref = unsafe { &*resources };
    let mut result = None;
    let mut last_error = None;
    for index in 0..resources_ref.count_planes as usize {
        let plane_id = unsafe { *resources_ref.planes.add(index) };
        let plane = unsafe { drmModeGetPlane(fd, plane_id) };
        if plane.is_null() {
            continue;
        }
        let is_active = unsafe { (*plane).crtc_id == crtc_id && (*plane).fb_id != 0 };
        unsafe { drmModeFreePlane(plane) };
        if !is_active {
            continue;
        }

        let plane_type = get_property(fd, plane_id, DRM_MODE_OBJECT_PLANE, "type")?;
        if plane_type.value != DRM_PLANE_TYPE_PRIMARY {
            continue;
        }

        let property_names = [
            "FB_ID", "CRTC_ID", "SRC_X", "SRC_Y", "SRC_W", "SRC_H", "CRTC_X", "CRTC_Y", "CRTC_W",
            "CRTC_H",
        ];
        let mut properties = Vec::with_capacity(property_names.len());
        for name in property_names {
            let property = get_property(fd, plane_id, DRM_MODE_OBJECT_PLANE, name)?;
            properties.push((name.to_owned(), property.id, property.value));
        }
        let color_pipeline = get_property(fd, plane_id, DRM_MODE_OBJECT_PLANE, "COLOR_PIPELINE")?;

        for (pipeline_id, pipeline_name) in color_pipeline.enums.clone() {
            if pipeline_id == 0 || pipeline_name == "Bypass" {
                continue;
            }
            match find_3d_lut(fd, pipeline_id as u32) {
                Ok((lut_id, lut_data, lut_bypass, lut_size)) => {
                    result = Some(PlaneState {
                        plane_id,
                        properties,
                        color_pipeline,
                        lut_data,
                        lut_bypass,
                        lut_id,
                        lut_size,
                        corrected_pipeline_id: pipeline_id,
                    });
                    break;
                }
                Err(error) => last_error = Some(error),
            }
        }
        if result.is_some() {
            break;
        }
    }

    unsafe { drmModeFreePlaneResources(resources) };
    result.ok_or_else(|| {
        last_error
            .unwrap_or_else(|| anyhow::anyhow!("no active primary plane exposes COLOR_PIPELINE"))
    })
}

fn add_atomic_property(
    request: *mut DrmModeAtomicReq,
    object_id: u32,
    property_id: u32,
    value: u64,
) -> Result<()> {
    if unsafe { drmModeAtomicAddProperty(request, object_id, property_id, value) } < 0 {
        return Err(c_error("add DRM atomic property"));
    }
    Ok(())
}

fn atomic_commit(fd: c_int, properties: &[(u32, u32, u64)], flags: u32) -> Result<()> {
    let request = unsafe { drmModeAtomicAlloc() };
    if request.is_null() {
        return Err(c_error("allocate DRM atomic request"));
    }

    let result = (|| {
        for (object_id, property_id, value) in properties {
            add_atomic_property(request, *object_id, *property_id, *value)?;
        }
        if unsafe { drmModeAtomicCommit(fd, request, flags, ptr::null_mut()) } != 0 {
            return Err(c_error("commit DRM atomic request"));
        }
        Ok(())
    })();

    unsafe { drmModeAtomicFree(request) };
    result
}

fn make_scanout_buffer(
    display: &Display,
    rgba: &[u8],
    image_width: u32,
    image_height: u32,
) -> Result<DumbBuffer> {
    let width = u32::from(display.mode.hdisplay);
    let height = u32::from(display.mode.vdisplay);
    if width == 0 || height == 0 {
        bail!("active eDP mode has zero dimensions");
    }

    let mut buffer = DumbBuffer {
        fd: display.fd,
        handle: 0,
        pitch: 0,
        size: 0,
        mapping: ptr::null_mut(),
        framebuffer_id: 0,
    };
    let result = unsafe {
        drmModeCreateDumbBuffer(
            display.fd,
            width,
            height,
            32,
            0,
            &mut buffer.handle,
            &mut buffer.pitch,
            &mut buffer.size,
        )
    };
    if result != 0 {
        return Err(c_error("allocate DRM dumb buffer"));
    }

    let mut offset = 0u64;
    if unsafe { drmModeMapDumbBuffer(display.fd, buffer.handle, &mut offset) } != 0 {
        return Err(c_error("map DRM dumb buffer"));
    }
    buffer.mapping = unsafe {
        libc::mmap(
            ptr::null_mut(),
            buffer.size as usize,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            display.fd,
            offset as libc::off_t,
        )
    };
    if buffer.mapping == libc::MAP_FAILED {
        buffer.mapping = ptr::null_mut();
        return Err(c_error("mmap DRM dumb buffer"));
    }

    fill_letterboxed(
        buffer.mapping.cast::<u8>(),
        buffer.pitch,
        width,
        height,
        rgba,
        image_width,
        image_height,
    );

    let handles = [buffer.handle, 0, 0, 0];
    let pitches = [buffer.pitch, 0, 0, 0];
    let offsets = [0, 0, 0, 0];
    if unsafe {
        drmModeAddFB2(
            display.fd,
            width,
            height,
            DRM_FORMAT_XRGB8888,
            handles.as_ptr(),
            pitches.as_ptr(),
            offsets.as_ptr(),
            &mut buffer.framebuffer_id,
            0,
        )
    } != 0
    {
        return Err(c_error("create XRGB8888 framebuffer"));
    }

    Ok(buffer)
}

fn fill_letterboxed(
    target: *mut u8,
    pitch: u32,
    target_width: u32,
    target_height: u32,
    rgba: &[u8],
    image_width: u32,
    image_height: u32,
) {
    unsafe { ptr::write_bytes(target, 0, pitch as usize * target_height as usize) };

    let target_aspect = u64::from(target_width) * u64::from(image_height);
    let image_aspect = u64::from(image_width) * u64::from(target_height);
    let (draw_width, draw_height) = if image_aspect > target_aspect {
        (
            target_width,
            ((u64::from(image_height) * u64::from(target_width) / u64::from(image_width)) as u32)
                .max(1),
        )
    } else {
        (
            ((u64::from(image_width) * u64::from(target_height) / u64::from(image_height)) as u32)
                .max(1),
            target_height,
        )
    };
    let left = (target_width - draw_width) / 2;
    let top = (target_height - draw_height) / 2;

    for y in 0..draw_height {
        let source_y = (u64::from(y) * u64::from(image_height) / u64::from(draw_height)) as usize;
        for x in 0..draw_width {
            let source_x = (u64::from(x) * u64::from(image_width) / u64::from(draw_width)) as usize;
            let source = (source_y * image_width as usize + source_x) * 4;
            let alpha = u32::from(rgba[source + 3]);
            let red = u32::from(rgba[source]) * alpha / 255;
            let green = u32::from(rgba[source + 1]) * alpha / 255;
            let blue = u32::from(rgba[source + 2]) * alpha / 255;
            let pixel = (red << 16) | (green << 8) | blue;
            let destination = unsafe {
                target
                    .add((top + y) as usize * pitch as usize + (left + x) as usize * 4)
                    .cast::<u32>()
            };
            unsafe { destination.write(pixel) };
        }
    }
}

fn plane_commit_values(
    plane: &PlaneState,
    display: &Display,
    buffer: &DumbBuffer,
    blob_id: Option<u32>,
) -> Vec<(u32, u32, u64)> {
    let width = u64::from(display.mode.hdisplay);
    let height = u64::from(display.mode.vdisplay);
    let mut values = Vec::with_capacity(13);
    for (name, property_id, _) in &plane.properties {
        let value = match name.as_str() {
            "FB_ID" => u64::from(buffer.framebuffer_id),
            "CRTC_ID" => u64::from(display.crtc_id),
            "SRC_X" | "SRC_Y" | "CRTC_X" | "CRTC_Y" => 0,
            "SRC_W" => width << 16,
            "SRC_H" => height << 16,
            "CRTC_W" => width,
            "CRTC_H" => height,
            _ => continue,
        };
        values.push((plane.plane_id, *property_id, value));
    }

    values.extend(lut_commit_values(plane, blob_id));
    values
}

fn lut_commit_values(plane: &PlaneState, blob_id: Option<u32>) -> Vec<(u32, u32, u64)> {
    let mut values = vec![(
        plane.plane_id,
        plane.color_pipeline.id,
        if blob_id.is_some() {
            plane.corrected_pipeline_id
        } else {
            0
        },
    )];
    if let Some(blob_id) = blob_id {
        values.push((plane.lut_id, plane.lut_bypass.id, 0));
        values.push((plane.lut_id, plane.lut_data.id, u64::from(blob_id)));
    }
    values
}

fn restore_plane_values(plane: &PlaneState) -> Vec<(u32, u32, u64)> {
    let mut values = plane
        .properties
        .iter()
        .map(|(_, property_id, value)| (plane.plane_id, *property_id, *value))
        .collect::<Vec<_>>();
    values.push((
        plane.plane_id,
        plane.color_pipeline.id,
        plane.color_pipeline.value,
    ));
    values.push((plane.lut_id, plane.lut_data.id, plane.lut_data.value));
    values.push((plane.lut_id, plane.lut_bypass.id, plane.lut_bypass.value));
    values
}

fn create_lut_blob(fd: c_int, lut: &[u32]) -> Result<PropertyBlob> {
    let mut blob_id = 0;
    if unsafe {
        drmModeCreatePropertyBlob(
            fd,
            lut.as_ptr().cast(),
            std::mem::size_of_val(lut),
            &mut blob_id,
        )
    } != 0
    {
        return Err(c_error("create 3D LUT property blob"));
    }
    Ok(PropertyBlob { fd, id: blob_id })
}

pub(crate) fn run(args: &[String]) -> Result<()> {
    let args = parse_arguments(args)?;
    let lut_values = load_lut(&args.lut)?;
    let TestAction::ShowImage { path, mode } = args.action else {
        let display = open_i915_edp()?;
        let plane = find_plane(display.fd, display.crtc_id)?;
        let blob = create_lut_blob(display.fd, &lut_values)?;
        let values = lut_commit_values(&plane, Some(blob.id));
        atomic_commit(display.fd, &values, DRM_MODE_ATOMIC_TEST_ONLY)
            .context("DRM atomic TEST_ONLY rejected the LUT update")?;
        atomic_commit(display.fd, &values, 0).context("submit 3D LUT")?;

        // The committed DRM state holds its own reference to the LUT blob.
        println!(
            "Applied 3D LUT on CRTC {}, primary plane {}, pipeline {}, colorop {}, blob {}",
            display.crtc_id, plane.plane_id, plane.corrected_pipeline_id, plane.lut_id, blob.id
        );
        return Ok(());
    };

    let (rgba, image_width, image_height) = load_png(&path)?;
    let terminal = RawTerminal::new()?;
    let display = open_i915_edp()?;
    let plane = find_plane(display.fd, display.crtc_id)?;
    if plane.lut_size != LUT_SIZE as u64 {
        bail!("3D LUT has size {}, expected {LUT_SIZE}", plane.lut_size);
    }

    let buffer = make_scanout_buffer(&display, &rgba, image_width, image_height)?;
    let corrected = mode == DisplayMode::Corrected;
    let blob = if corrected {
        Some(create_lut_blob(display.fd, &lut_values)?)
    } else {
        None
    };
    let test_values =
        plane_commit_values(&plane, &display, &buffer, blob.as_ref().map(|blob| blob.id));
    atomic_commit(
        display.fd,
        &test_values,
        DRM_MODE_ATOMIC_TEST_ONLY | DRM_MODE_ATOMIC_ALLOW_MODESET,
    )
    .context("DRM atomic TEST_ONLY rejected the requested test image and LUT")?;
    atomic_commit(display.fd, &test_values, DRM_MODE_ATOMIC_ALLOW_MODESET)
        .context("submit direct DRM test image")?;

    eprintln!(
        "eDP scanout active at {}x{} on CRTC {} using primary plane {} ({})",
        display.mode.hdisplay,
        display.mode.vdisplay,
        display.crtc_id,
        plane.plane_id,
        if corrected { "corrected" } else { "original" }
    );
    let wait_result = terminal.wait();
    let restore_result = atomic_commit(
        display.fd,
        &restore_plane_values(&plane),
        DRM_MODE_ATOMIC_ALLOW_MODESET,
    );
    restore_result.context("restore the previous DRM plane state")?;
    eprintln!("Restored the previous DRM plane state.");
    wait_result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_lut_uses_b_fastest_hardware_traversal() {
        let mut source = vec![0u16; LUT_ENTRIES * 3];
        for red in 0..LUT_SIZE {
            for green in 0..LUT_SIZE {
                for blue in 0..LUT_SIZE {
                    let honor_index = (red * LUT_SIZE + green) * LUT_SIZE + blue;
                    source[honor_index * 3] = (red * 16 + green) as u16;
                    source[honor_index * 3 + 1] = (green * 16 + blue) as u16;
                    source[honor_index * 3 + 2] = (blue * 16 + red) as u16;
                }
            }
        }

        let actual = encode_lut(&source).unwrap();
        for red in 0..LUT_SIZE {
            for green in 0..LUT_SIZE {
                for blue in 0..LUT_SIZE {
                    let hardware_index = (red * LUT_SIZE + green) * LUT_SIZE + blue;
                    let expected = ((u64::from((red * 16 + green) as u16) * u64::from(u32::MAX)
                        + 2047)
                        / 4095) as u32;
                    assert_eq!(actual[hardware_index * 4], expected);
                    assert_eq!(actual[hardware_index * 4 + 3], 0);
                }
            }
        }
    }

    #[test]
    fn rejects_wrong_lut_length() {
        assert!(encode_lut(&[]).is_err());
    }

    #[test]
    fn parses_factory_lut_and_verifies_bcc() {
        let values = (0..LUT_ENTRIES * 3)
            .map(|index| (index % 4096) as u16)
            .collect::<Vec<_>>();
        let checksum = values
            .iter()
            .fold(0u8, |checksum, value| checksum ^ (*value as u8));
        let feature = values
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let xml = format!(
            "<DisplayEngineConfig><GMP_Feature>{feature}</GMP_Feature><BCC_Feature>{checksum}</BCC_Feature></DisplayEngineConfig>"
        );

        assert_eq!(parse_lut_values(&xml).unwrap(), values);
        let incorrect_checksum = checksum.wrapping_add(1);
        assert!(
            parse_lut_values(&xml.replace(
                &format!("<BCC_Feature>{checksum}</BCC_Feature>"),
                &format!("<BCC_Feature>{incorrect_checksum}</BCC_Feature>")
            ))
            .is_err()
        );
    }

    #[test]
    fn command_requires_all_options_and_known_mode() {
        assert!(parse_arguments(&[]).is_err());
        assert!(
            parse_arguments(&[
                "--lut".into(),
                "lut.xml".into(),
                "--image".into(),
                "image.png".into(),
                "--mode".into(),
                "invalid".into(),
            ])
            .is_err()
        );
    }

    #[test]
    fn lut_only_requires_xml_and_rejects_image_and_original_mode() {
        let args = ["--lut-only", "--lut", "lut.xml"].map(str::to_owned);
        assert!(matches!(
            parse_arguments(&args).unwrap().action,
            TestAction::LutOnly
        ));
        assert!(parse_arguments(&args[..1]).is_err());
        for conflicting_args in [["--image", "chart.png"], ["--mode", "original"]] {
            let mut args = args.to_vec();
            args.extend(conflicting_args.map(str::to_owned));
            assert!(parse_arguments(&args).is_err());
        }
    }
}
