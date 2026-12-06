use crate::compiler::SwfCompiler;
use crate::util::read_bytes;
use crate::util::write_bytes_and_verify_if_changed;
use anyhow::anyhow;
use asc_compiler::{Options, Source, SourceLoader, panic_message, run_on_compiler_stack};
use ruffle_core::Color;
use ruffle_core::swf::{
    Compression, DoAbc2, DoAbc2Flag, FileAttributes, Fixed8, Header, Rectangle, SwfStr,
    SymbolClassLink, Tag, Twips,
};
use serde::Deserialize;
use std::path::Path;
use vfs::VfsPath;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StageTransform {
    pub x: f64,
    pub y: f64,
}

impl Default for StageTransform {
    fn default() -> Self {
        Self { x: 0.0, y: 0.0 }
    }
}

#[derive(Clone, Deserialize, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct AscOptions {
    pub target: String,
    pub class: Option<String>,
    pub scripts: Vec<String>,
    pub swf_version: Option<u8>,
    pub stage_transform: StageTransform,
    pub use_network: Option<bool>,
    pub optimize: Option<bool>,
    pub debug: Option<bool>,
    /// Provenance, not read by the test runner: SHA-256 of the options and sources that asc.jar
    /// (the Java compiler asc-rs replaced) built the committed `target` from. asc-rs's
    /// `asc-corpus` uses the SWFs whose hash still matches as references; see `tests/README.md`.
    pub source_sha256: Option<String>,
}

impl AscOptions {
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.swf_version.is_none() {
            return Err(anyhow::anyhow!("Missing swf_version"));
        }
        if self.class.is_none() {
            return Err(anyhow::anyhow!("Missing class"));
        }
        if self.scripts.is_empty() {
            return Err(anyhow::anyhow!("Missing scripts"));
        }
        Ok(())
    }

    pub fn create_compiler(&self) -> anyhow::Result<Box<dyn SwfCompiler>> {
        Ok(Box::new(AscCompiler {
            target: self.target.clone(),
            class: self.class.as_ref().unwrap().to_string(),
            scripts: self.scripts.clone(),
            swf_version: self.swf_version.unwrap(),
            stage_transform: self.stage_transform,
            use_network: self.use_network.unwrap_or(false),
            optimize: self.optimize.unwrap_or(true),
            debug: self.debug.unwrap_or(false),
        }))
    }
}

impl Default for AscOptions {
    fn default() -> Self {
        Self {
            target: "test.swf".to_string(),
            class: None,
            scripts: vec![],
            swf_version: None,
            stage_transform: Default::default(),
            use_network: None,
            optimize: None,
            debug: None,
            source_sha256: None,
        }
    }
}

struct SwfMetadata {
    width: f64,
    height: f64,
    frame_rate: f32,
    background_color: Option<Color>,
}

#[derive(Debug)]
pub struct AscCompiler {
    target: String,
    class: String,
    scripts: Vec<String>,
    swf_version: u8,
    stage_transform: StageTransform,
    use_network: bool,
    optimize: bool,
    debug: bool,
}

impl SwfCompiler for AscCompiler {
    fn compile(self: Box<Self>, root_dir: &VfsPath, verify_if_changed: bool) -> anyhow::Result<()> {
        // The command line the tests have always given asc.jar's `Main` (which ignores
        // `-optimize`), compiled in-process by asc-rs with the scripts read from `root_dir`.
        let mut args = vec!["-AS3", "-md", "-import", ruffle_core::PLAYERGLOBAL_ABC_PATH];

        if self.optimize {
            args.push("-optimize");
        }

        if self.debug {
            args.push("-d");
        }

        let class_script = format!("{}.as", self.class);

        for script in &self.scripts {
            if script != &class_script {
                args.push("-in");
                args.push(script);
            }
        }

        args.push(&class_script);

        let args: Vec<String> = args.into_iter().map(str::to_owned).collect();
        let opts = Options::from_main_args(&args).map_err(|e| anyhow!("asc: {e}"))?;
        let loader = VfsLoader(root_dir);
        let abc_bytes = match run_on_compiler_stack(|| {
            asc_compiler::compile(&opts, Source::new(&class_script), &loader)
        }) {
            Ok(Ok(output)) => output.abc,
            Ok(Err(failure)) => return Err(anyhow!("Compiling failed:\n{failure}")),
            Err(panic) => {
                return Err(anyhow!("asc: internal error: {}", panic_message(&*panic)));
            }
        };
        let swf_bytes = self.build_swf(&abc_bytes)?;

        let output_path = root_dir.join(&self.target)?;

        write_bytes_and_verify_if_changed(&output_path, &swf_bytes, verify_if_changed)
    }
}

/// Reads the scripts (relative paths) from the test's directory, and playerglobal (an absolute
/// path) from the file system.
struct VfsLoader<'a>(&'a VfsPath);

impl SourceLoader for VfsLoader<'_> {
    fn load(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        if path.is_absolute() {
            return std::fs::read(path);
        }
        let path = path
            .to_str()
            .ok_or_else(|| std::io::Error::other(format!("not UTF-8: {}", path.display())))?;
        self.0
            .join(path)
            .and_then(|p| read_bytes(&p))
            .map_err(std::io::Error::other)
    }
}

impl AscCompiler {
    fn build_swf(&self, abc_bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
        let metadata = read_swf_metadata(abc_bytes, &self.class)?;
        let StageTransform { x, y } = self.stage_transform;

        let header = Header {
            compression: Compression::None,
            version: self.swf_version,
            stage_size: Rectangle {
                x_min: Twips::from_pixels(x),
                x_max: Twips::from_pixels(x + metadata.width),
                y_min: Twips::from_pixels(y),
                y_max: Twips::from_pixels(y + metadata.height),
            },
            frame_rate: Fixed8::from_f32(metadata.frame_rate),
            num_frames: 1,
        };

        let mut attributes = FileAttributes::IS_ACTION_SCRIPT_3;
        if self.use_network {
            attributes.set(FileAttributes::USE_NETWORK_SANDBOX, true);
        }

        let mut tags = Vec::new();
        tags.push(Tag::FileAttributes(attributes));
        if let Some(color) = metadata.background_color {
            tags.push(Tag::SetBackgroundColor(color));
        }
        tags.push(Tag::DoAbc2(DoAbc2 {
            flags: DoAbc2Flag::LAZY_INITIALIZE,
            name: SwfStr::from_utf8_str(""),
            data: abc_bytes,
        }));
        tags.push(Tag::SymbolClass(vec![SymbolClassLink {
            id: 0,
            class_name: SwfStr::from_utf8_str(&self.class),
        }]));
        tags.push(Tag::ShowFrame);

        let mut swf_bytes = Vec::new();
        ruffle_core::swf::write_swf(&header, &tags, &mut swf_bytes)?;

        Ok(swf_bytes)
    }
}

fn read_swf_metadata(abc_bytes: &[u8], class: &str) -> anyhow::Result<SwfMetadata> {
    use ruffle_core::swf::avm2::read::Reader;
    use ruffle_core::swf::avm2::types::Multiname;

    let abc = Reader::new(abc_bytes).read().unwrap();
    let strings = &abc.constant_pool.strings;

    let mut ret = SwfMetadata {
        width: 550.0,
        height: 400.0,
        frame_rate: 24.0,
        background_color: None,
    };

    let Some(class_trait) = abc
        .scripts
        .iter()
        .flat_map(|s| s.traits.owned())
        .filter(|t| t.name.0 != 0)
        .find(|t| {
            matches!(
                abc.constant_pool.multinames[t.name.0 as usize - 1],
                Multiname::QName { name, .. }
                if std::str::from_utf8(&strings[name.0 as usize - 1]).unwrap_or("") == class
            )
        })
    else {
        return Ok(ret);
    };

    let Some(metadata) = class_trait
        .metadata
        .iter()
        .map(|&idx| &abc.metadata[idx.0 as usize])
        .find(|m| m.name.0 != 0 && strings[m.name.0 as usize - 1] == *b"SWF")
    else {
        return Ok(ret);
    };

    for item in &metadata.items {
        if item.key.0 == 0 || item.value.0 == 0 {
            continue;
        }
        let key = &strings[item.key.0 as usize - 1];
        let value = std::str::from_utf8(&strings[item.value.0 as usize - 1]).unwrap();

        match key {
            b"width" => ret.width = value.parse()?,
            b"height" => ret.height = value.parse()?,
            b"frameRate" => ret.frame_rate = value.parse()?,
            b"backgroundColor" => ret.background_color = Some(parse_metadata_color(value)?),
            key => {
                return Err(anyhow!(
                    "Unknown SWF annotation key: {}",
                    String::from_utf8_lossy(key)
                ));
            }
        }
    }

    Ok(ret)
}

fn parse_metadata_color(str: &str) -> anyhow::Result<Color> {
    let hex = str
        .strip_prefix('#')
        .ok_or_else(|| anyhow!("Color must start with '#': {}", str))?;
    let rgb = u32::from_str_radix(hex, 16).map_err(|_| anyhow!("Invalid color value: {}", str))?;
    Ok(Color::from_rgb(rgb, 255))
}
