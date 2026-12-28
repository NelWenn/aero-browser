//! Générateur déterministe des icônes de la coque native.
//!
//! Sources : les SVG officiels Lucide 1.94.0 de `assets/icons/lucide/` et les deux formes du logo
//! AERO de `assets/icons/aero/`, dans la même grille de 24, puis les logos en couleurs de
//! `assets/icons/sites/`.
//! Le build convertit un sous-ensemble strict (`path`, `rect`, `circle`, `line`) en
//! commandes vectorielles et produit un type `Icon` : une icône absente du dossier est
//! une erreur de compilation. Aucun analyseur SVG n'est embarqué dans l'application.
//! L'analyseur vient du prototype validé `prototypes/step0/build.rs`.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug)]
enum Cmd {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icons");
    println!("cargo:rerun-if-changed=src/ui/tide/tide.glsl");
    println!("cargo:rerun-if-changed=src/setup/show.glsl");
    println!("cargo:rerun-if-changed=config/aero.manifest");
    // L'installateur dit à Windows qu'il ne demande aucun droit et qu'il suit la densité de l'écran.
    if env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("config/aero.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest.display()
        );
        // Ses bibliothèques viennent de System32 seulement : une page peut en déposer une fausse à
        // côté de lui, dans Téléchargements.
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    let icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icons");
    let mut files: Vec<_> = ["aero", "lucide"]
        .into_iter()
        .flat_map(|dir| fs::read_dir(icons.join(dir)).expect("dossier d'icônes introuvable"))
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "svg"))
        .collect();
    files.sort();

    let (mut variants, mut shapes, mut markup) = (String::new(), String::new(), String::new());
    for path in &files {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("nom d'icône invalide");
        let svg = fs::read_to_string(path).expect("lecture SVG impossible");
        let cmds = parse_svg(&svg).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!cmds.is_empty(), "{name}: aucune géométrie trouvée");

        let _ = writeln!(variants, "    {},", pascal_case(name));
        shapes.push_str("    &[");
        for cmd in &cmds {
            let _ = match cmd {
                Cmd::Move(x, y) => write!(shapes, "IconCmd::Move({x:.4}, {y:.4}), "),
                Cmd::Line(x, y) => write!(shapes, "IconCmd::Line({x:.4}, {y:.4}), "),
                Cmd::Cubic(a, b, c, d, e, f) => write!(
                    shapes,
                    "IconCmd::Cubic({a:.4}, {b:.4}, {c:.4}, {d:.4}, {e:.4}, {f:.4}), "
                ),
                Cmd::Close => write!(shapes, "IconCmd::Close, "),
            };
        }
        shapes.push_str("],\n");

        // Contenu de <svg>…</svg>, réutilisé tel quel par les pages internes.
        let start = svg
            .find("<svg")
            .and_then(|i| svg[i..].find('>').map(|j| i + j + 1));
        let inner =
            &svg[start.expect("balise <svg> absente")..svg.rfind("</svg>").expect("</svg> absent")];
        let inner: Vec<&str> = inner
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        let _ = writeln!(markup, "    r#\"{}\"#,", inner.concat());
    }

    // Logos des sites : une couche par tracé, avec sa couleur, dans l'ordre du dessin.
    let mut sites: Vec<_> = fs::read_dir(icons.join("sites"))
        .expect("dossier des logos introuvable")
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "svg"))
        .collect();
    sites.sort();
    let mut logos = String::new();
    for path in &sites {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("nom de logo invalide");
        let svg = fs::read_to_string(path).expect("lecture SVG impossible");
        let (mut layers, mut markup) = (String::new(), String::new());
        for rest in svg.split("<path").skip(1) {
            let tag = format!("<path{}>", rest.split('>').next().unwrap_or_default());
            let fill = attr(&tag, "fill").unwrap_or_else(|| panic!("{name}: tracé sans couleur"));
            let cmds = parse_svg(&tag).unwrap_or_else(|e| panic!("{name}: {e}"));
            let _ = write!(layers, "(0x{}, &[", fill.trim_start_matches('#'));
            for cmd in &cmds {
                let _ = write!(layers, "IconCmd::{cmd:?}, ");
            }
            layers.push_str("]), ");
            markup += &tag;
        }
        let id = name.to_uppercase().replace('-', "_");
        let _ = writeln!(
            logos,
            "pub static {id}: Logo = Logo {{ layers: &[{layers}], markup: {markup:?} }};"
        );
    }

    let count = files.len();
    let out = format!(
        "// @generated par build.rs depuis assets/icons (logo AERO et Lucide 1.94.0, ISC).\n\
         /// Icônes embarquées (nom du fichier en PascalCase).\n\
         #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]\n\
         pub enum Icon {{\n{variants}}}\n\n\
         static ICON_SHAPES: [&[IconCmd]; {count}] = [\n{shapes}];\n\n\
         static ICON_MARKUP: [&str; {count}] = [\n{markup}];\n\n{logos}"
    );
    let out_dir = env::var("OUT_DIR").expect("OUT_DIR absent");
    fs::write(Path::new(&out_dir).join("lucide_icons.rs"), out)
        .expect("écriture de la table d'icônes");
    fs::write(Path::new(&out_dir).join("tide.rs"), shaders()).expect("écriture des effets");
}

// ------------------------------------------------------------------------------- Effets

/// Passes de l'installateur, dans `tide.glsl` puis `show.glsl`.
const PASSES: [&str; 21] = [
    "walls", "carry", "push", "diverge", "relax", "project", "paths", "drift", "haze", "settle",
    "weave", "light", "shrink", "absorbed", "swell", "breeze", "wash", "gloss", "opening", "show",
    "flight",
];

/// Ce que HLSL dit autrement. Les textures se lisent toutes avec le même échantillonneur.
const HLSL: &str = "\
#define vec2 float2
#define vec3 float3
#define vec4 float4
#define ivec2 int2
#define mix lerp
#define fract frac
#define atan atan2
#define sampler2D Texture2D
#define texture(t, p) t.SampleLevel(smooth, p, 0)
#define texelFetch(t, i, l) t.Load(int3(i, l))
SamplerState smooth : register(s0);
static float2 frag;
static float4 o0, o1, o2;
";

/// Compile les effets une fois pour toutes : sur le PC, le compilateur de Direct3D mettrait
/// plusieurs secondes. Rend une table Rust : code, et place de chaque uniforme.
fn shaders() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let source = ["ui/tide/tide.glsl", "setup/show.glsl"]
        .map(|file| {
            fs::read_to_string(root.join(file))
                .expect("lecture des effets")
                .replace('\r', "")
        })
        .concat();
    let mut sections = std::collections::BTreeMap::new();
    for part in source.split("\n//# ").skip(1) {
        let (head, body) = part.split_once('\n').expect("section sans corps");
        let mut words = head.split_whitespace();
        let name = words.next().expect("section sans nom");
        let outs: usize = words
            .next()
            .map_or(1, |n| n.parse().expect("nombre de sorties"));
        sections.insert(name, (outs, body));
    }
    fn gather<'a>(
        name: &'a str,
        sections: &std::collections::BTreeMap<&'a str, (usize, &'a str)>,
        done: &mut Vec<&'a str>,
        out: &mut String,
    ) {
        if done.contains(&name) {
            return;
        }
        done.push(name);
        for line in sections
            .get(name)
            .unwrap_or_else(|| panic!("section {name} absente"))
            .1
            .lines()
        {
            match line.strip_prefix("//+ ") {
                Some(other) => gather(other.trim(), sections, done, out),
                None => {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
    }
    let vertex = compile(
        "vertex",
        "float4 main(uint i : SV_VertexID) : SV_Position { return float4(i == 1 ? 3 : -1, i == 2 ? -3 : 1, 0, 1); }",
        "vs_4_0",
    );
    let mut table = format!("pub static VERTEX: &[u8] = &{vertex:?};\n");
    let translate = |name: &'static str| {
        let (mut body, mut done) = (String::new(), Vec::new());
        gather("common", &sections, &mut done, &mut body);
        gather(name, &sections, &mut done, &mut body);
        let (mut code, mut fields) = (String::new(), String::new());
        let (mut uniforms, mut textures, mut at) = (String::new(), Vec::new(), 0);
        for line in body.lines() {
            // Plusieurs déclarations peuvent partager une ligne.
            let mut rest = line;
            while let Some((kind, names, after)) = rest.strip_prefix("uniform ").and_then(|r| {
                let (names, after) = r.split_once(';')?;
                let (kind, names) = names.split_once(' ')?;
                Some((kind, names, after.trim_start()))
            }) {
                rest = after;
                for one in names.split(',').map(str::trim) {
                    if kind == "sampler2D" {
                        let _ =
                            writeln!(fields, "Texture2D {one} : register(t{});", textures.len());
                        textures.push(one);
                        continue;
                    }
                    let (id, count) = match one.split_once('[') {
                        Some((id, n)) => (id, n.trim_end_matches(']').parse().expect("tableau")),
                        None => (one, 1),
                    };
                    let width: usize = kind
                        .strip_prefix("vec")
                        .map_or(1, |n| n.parse().expect("vecteur"));
                    let _ = writeln!(code, "  {kind} {one} : packoffset(c{at});");
                    let _ = write!(uniforms, "({id:?}, {at}, {width}, {count}), ");
                    at += count;
                }
            }
            fields.push_str(rest);
            fields.push('\n');
        }
        let outs = |one: fn(usize) -> String| (0..sections[name].0).map(one).collect::<String>();
        let hlsl = format!(
            "{HLSL}cbuffer Uniforms : register(b0) {{\n{code}}};\n{fields}\n\
             struct Out {{ {} }};\n\
             Out main(float4 at : SV_Position) {{ Out o; frag = at.xy; o0 = o1 = o2 = 0; shade(); {} return o; }}\n",
            outs(|i| format!("float4 t{i} : SV_Target{i}; ")),
            outs(|i| format!("o.t{i} = o{i}; ")),
        );
        let bytes = compile(name, &hlsl, "ps_4_0");
        format!(
            "pub static {}: Shader = Shader {{ name: {name:?}, code: &{bytes:?}, uniforms: &[{uniforms}], textures: &{textures:?}, rows: {at} }};\n",
            name.to_uppercase()
        )
    };
    std::thread::scope(|scope| {
        let translate = &translate;
        let work = PASSES.map(|name| scope.spawn(move || translate(name)));
        table.extend(work.map(|one| one.join().expect("effet refusé, voir plus haut")));
    });
    table
}

/// Compilateur de Direct3D, présent dans tout Windows.
#[cfg(windows)]
fn compile(name: &str, source: &str, target: &str) -> Vec<u8> {
    use std::ffi::{CString, c_char, c_void};
    use std::ptr;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryA(name: *const c_char) -> *mut c_void;
        fn GetProcAddress(library: *mut c_void, name: *const c_char) -> *const c_void;
    }
    type Compile = unsafe extern "system" fn(
        *const u8,
        usize,
        *const c_char,
        *const c_void,
        *mut c_void,
        *const c_char,
        *const c_char,
        u32,
        u32,
        *mut *mut Blob,
        *mut *mut Blob,
    ) -> i32;
    #[repr(C)]
    struct Blob(*const Methods);
    #[repr(C)]
    struct Methods {
        unknown: [*const c_void; 3],
        data: unsafe extern "system" fn(*mut Blob) -> *const u8,
        size: unsafe extern "system" fn(*mut Blob) -> usize,
    }
    const OPTIMIZATION_LEVEL3: u32 = 1 << 15;
    let text = |s: &str| CString::new(s).expect("texte sans zéro");
    let (label, entry, target) = (text(name), text("main"), text(target));
    // SAFETY: signature de d3dcompiler.h ; chaque objet rendu est lu avant la fin du programme.
    unsafe {
        let library = LoadLibraryA(c"d3dcompiler_47.dll".as_ptr());
        let found = GetProcAddress(library, c"D3DCompile".as_ptr());
        assert!(!found.is_null(), "d3dcompiler_47.dll est introuvable");
        let compile: Compile = std::mem::transmute(found);
        let (mut code, mut errors) = (ptr::null_mut(), ptr::null_mut());
        let result = compile(
            source.as_ptr(),
            source.len(),
            label.as_ptr(),
            ptr::null(),
            ptr::null_mut(),
            entry.as_ptr(),
            target.as_ptr(),
            OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            &mut errors,
        );
        let read = |blob: *mut Blob| {
            let methods = &*(*blob).0;
            std::slice::from_raw_parts((methods.data)(blob), (methods.size)(blob)).to_vec()
        };
        if result < 0 {
            let said = if errors.is_null() {
                Vec::new()
            } else {
                read(errors)
            };
            for (i, line) in source.lines().enumerate() {
                eprintln!("{:4} {line}", i + 1);
            }
            panic!("effet {name} : {}", String::from_utf8_lossy(&said));
        }
        read(code)
    }
}

/// Ailleurs, l'installateur ne se lance pas : seule la table compte pour vérifier les types.
#[cfg(not(windows))]
fn compile(_name: &str, _source: &str, _target: &str) -> Vec<u8> {
    Vec::new()
}

/// `panel-left-close` → `PanelLeftClose`.
fn pascal_case(name: &str) -> String {
    name.split('-')
        .map(|part| part[..1].to_ascii_uppercase() + &part[1..])
        .collect()
}

fn parse_svg(svg: &str) -> Result<Vec<Cmd>, String> {
    let mut cmds = Vec::new();
    let mut rest = svg;
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt + 1..];
        let Some(gt) = rest.find('>') else { break };
        let tag = rest[..gt].trim();
        rest = &rest[gt + 1..];
        if tag.starts_with('/') || tag.starts_with('!') || tag.starts_with('?') {
            continue;
        }
        let name = tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        match name {
            "path" => {
                let d = attr(tag, "d").ok_or_else(|| "path sans attribut d".to_string())?;
                let mut path = PathParser::new(&d);
                path.parse(&mut cmds)?;
            }
            "rect" => {
                let x = num_attr(tag, "x")?.unwrap_or(0.0);
                let y = num_attr(tag, "y")?.unwrap_or(0.0);
                let w = num_attr(tag, "width")?.ok_or("rect sans width")?;
                let h = num_attr(tag, "height")?.ok_or("rect sans height")?;
                let rx = num_attr(tag, "rx")?;
                let ry = num_attr(tag, "ry")?;
                push_rect(&mut cmds, x, y, w, h, rx, ry);
            }
            "circle" => {
                let cx = num_attr(tag, "cx")?.unwrap_or(0.0);
                let cy = num_attr(tag, "cy")?.unwrap_or(0.0);
                let r = num_attr(tag, "r")?.ok_or("circle sans r")?;
                push_circle(&mut cmds, cx, cy, r);
            }
            "line" => {
                let x1 = num_attr(tag, "x1")?.unwrap_or(0.0);
                let y1 = num_attr(tag, "y1")?.unwrap_or(0.0);
                let x2 = num_attr(tag, "x2")?.unwrap_or(0.0);
                let y2 = num_attr(tag, "y2")?.unwrap_or(0.0);
                cmds.push(Cmd::Move(x1, y1));
                cmds.push(Cmd::Line(x2, y2));
            }
            "svg" | "g" | "title" | "desc" => {}
            other => return Err(format!("élément SVG non pris en charge : <{other}>")),
        }
    }
    Ok(cmds)
}

fn attr(tag: &str, name: &str) -> Option<String> {
    // Espace initiale : `x="` ne doit pas être trouvé dans `rx="`.
    let pat = format!(" {name}=\"");
    let idx = tag.find(&pat)?;
    let rest = &tag[idx + pat.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn num_attr(tag: &str, name: &str) -> Result<Option<f32>, String> {
    match attr(tag, name) {
        Some(v) => v
            .trim()
            .parse::<f32>()
            .map(Some)
            .map_err(|_| format!("attribut {name} invalide : {v}")),
        None => Ok(None),
    }
}

fn push_rect(
    cmds: &mut Vec<Cmd>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rx: Option<f32>,
    ry: Option<f32>,
) {
    let mut rx = rx.unwrap_or(0.0).max(0.0);
    let mut ry = ry.unwrap_or(rx).max(0.0);
    if rx == 0.0 && ry > 0.0 {
        rx = ry;
    }
    if ry == 0.0 && rx > 0.0 {
        ry = rx;
    }
    rx = rx.min(w / 2.0);
    ry = ry.min(h / 2.0);
    const K: f32 = 0.552_284_8;
    let (kx, ky) = (rx * K, ry * K);
    cmds.push(Cmd::Move(x + rx, y));
    cmds.push(Cmd::Line(x + w - rx, y));
    cmds.push(Cmd::Cubic(
        x + w - rx + kx,
        y,
        x + w,
        y + ry - ky,
        x + w,
        y + ry,
    ));
    cmds.push(Cmd::Line(x + w, y + h - ry));
    cmds.push(Cmd::Cubic(
        x + w,
        y + h - ry + ky,
        x + w - rx + kx,
        y + h,
        x + w - rx,
        y + h,
    ));
    cmds.push(Cmd::Line(x + rx, y + h));
    cmds.push(Cmd::Cubic(
        x + rx - kx,
        y + h,
        x,
        y + h - ry + ky,
        x,
        y + h - ry,
    ));
    cmds.push(Cmd::Line(x, y + ry));
    cmds.push(Cmd::Cubic(x, y + ry - ky, x + rx - kx, y, x + rx, y));
    cmds.push(Cmd::Close);
}

fn push_circle(cmds: &mut Vec<Cmd>, cx: f32, cy: f32, r: f32) {
    const K: f32 = 0.552_284_8;
    let k = r * K;
    cmds.push(Cmd::Move(cx + r, cy));
    cmds.push(Cmd::Cubic(cx + r, cy + k, cx + k, cy + r, cx, cy + r));
    cmds.push(Cmd::Cubic(cx - k, cy + r, cx - r, cy + k, cx - r, cy));
    cmds.push(Cmd::Cubic(cx - r, cy - k, cx - k, cy - r, cx, cy - r));
    cmds.push(Cmd::Cubic(cx + k, cy - r, cx + r, cy - k, cx + r, cy));
    cmds.push(Cmd::Close);
}

struct PathParser<'a> {
    src: &'a [u8],
    pos: usize,
    cur: (f32, f32),
    start: (f32, f32),
}

impl<'a> PathParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src: src.as_bytes(),
            pos: 0,
            cur: (0.0, 0.0),
            start: (0.0, 0.0),
        }
    }

    fn skip_sep(&mut self) {
        while self.pos < self.src.len() {
            let c = self.src[self.pos];
            if c.is_ascii_whitespace() || c == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek_letter(&mut self) -> Option<char> {
        self.skip_sep();
        let c = *self.src.get(self.pos)?;
        if c.is_ascii_alphabetic() {
            Some(c as char)
        } else {
            None
        }
    }

    fn has_number(&mut self) -> bool {
        self.skip_sep();
        matches!(
            self.src.get(self.pos),
            Some(b'0'..=b'9' | b'+' | b'-' | b'.')
        )
    }

    fn number(&mut self) -> Result<f32, String> {
        self.skip_sep();
        let start = self.pos;
        if matches!(self.src.get(self.pos), Some(b'+' | b'-')) {
            self.pos += 1;
        }
        let mut digits = false;
        while matches!(self.src.get(self.pos), Some(b'0'..=b'9')) {
            self.pos += 1;
            digits = true;
        }
        if matches!(self.src.get(self.pos), Some(b'.')) {
            self.pos += 1;
            while matches!(self.src.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
                digits = true;
            }
        }
        if !digits {
            return Err(format!("nombre attendu à l'offset {}", start));
        }
        let text = std::str::from_utf8(&self.src[start..self.pos])
            .map_err(|_| "UTF-8 invalide".to_string())?;
        text.parse::<f32>()
            .map_err(|_| format!("nombre flottant invalide : {text}"))
    }

    fn flag(&mut self) -> Result<bool, String> {
        self.skip_sep();
        match self.src.get(self.pos) {
            Some(b'0') => {
                self.pos += 1;
                Ok(false)
            }
            Some(b'1') => {
                self.pos += 1;
                Ok(true)
            }
            _ => Err(format!("drapeau d'arc attendu à l'offset {}", self.pos)),
        }
    }

    fn parse(&mut self, out: &mut Vec<Cmd>) -> Result<(), String> {
        let mut cmd: Option<char> = None;
        loop {
            if let Some(letter) = self.peek_letter() {
                self.pos += 1;
                cmd = Some(letter);
            }
            let Some(c) = cmd else {
                return Err("commande de tracé attendue".to_string());
            };
            match c {
                'M' | 'm' => {
                    let relative = c == 'm';
                    let (x, y) = (self.number()?, self.number()?);
                    let p = if relative {
                        (self.cur.0 + x, self.cur.1 + y)
                    } else {
                        (x, y)
                    };
                    out.push(Cmd::Move(p.0, p.1));
                    self.cur = p;
                    self.start = p;
                    // Les paires suivantes sont implicitement des LineTo.
                    cmd = Some(if relative { 'l' } else { 'L' });
                }
                'L' | 'l' => {
                    let relative = c == 'l';
                    while self.has_number() {
                        let (x, y) = (self.number()?, self.number()?);
                        let p = if relative {
                            (self.cur.0 + x, self.cur.1 + y)
                        } else {
                            (x, y)
                        };
                        out.push(Cmd::Line(p.0, p.1));
                        self.cur = p;
                    }
                    cmd = None;
                }
                'H' | 'h' => {
                    let relative = c == 'h';
                    while self.has_number() {
                        let x = self.number()?;
                        let nx = if relative { self.cur.0 + x } else { x };
                        self.cur = (nx, self.cur.1);
                        out.push(Cmd::Line(self.cur.0, self.cur.1));
                    }
                    cmd = None;
                }
                'V' | 'v' => {
                    let relative = c == 'v';
                    while self.has_number() {
                        let y = self.number()?;
                        let ny = if relative { self.cur.1 + y } else { y };
                        self.cur = (self.cur.0, ny);
                        out.push(Cmd::Line(self.cur.0, self.cur.1));
                    }
                    cmd = None;
                }
                'C' | 'c' => {
                    let relative = c == 'c';
                    while self.has_number() {
                        let (x1, y1) = (self.number()?, self.number()?);
                        let (x2, y2) = (self.number()?, self.number()?);
                        let (x, y) = (self.number()?, self.number()?);
                        let (x1, y1, x2, y2, x, y) = if relative {
                            (
                                self.cur.0 + x1,
                                self.cur.1 + y1,
                                self.cur.0 + x2,
                                self.cur.1 + y2,
                                self.cur.0 + x,
                                self.cur.1 + y,
                            )
                        } else {
                            (x1, y1, x2, y2, x, y)
                        };
                        out.push(Cmd::Cubic(x1, y1, x2, y2, x, y));
                        self.cur = (x, y);
                    }
                    cmd = None;
                }
                'A' | 'a' => {
                    let relative = c == 'a';
                    while self.has_number() {
                        let rx = self.number()?;
                        let ry = self.number()?;
                        let rot = self.number()?;
                        let large = self.flag()?;
                        let sweep = self.flag()?;
                        let (x, y) = (self.number()?, self.number()?);
                        let end = if relative {
                            (self.cur.0 + x, self.cur.1 + y)
                        } else {
                            (x, y)
                        };
                        arc_to_cubics(self.cur, rx, ry, rot, large, sweep, end, out);
                        self.cur = end;
                    }
                    cmd = None;
                }
                'Z' | 'z' => {
                    out.push(Cmd::Close);
                    self.cur = self.start;
                    cmd = None;
                }
                other => return Err(format!("commande SVG non prise en charge : {other}")),
            }
            if cmd.is_none() && self.peek_letter().is_none() {
                break;
            }
        }
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn arc_to_cubics(
    start: (f32, f32),
    rx_in: f32,
    ry_in: f32,
    rotation_deg: f32,
    large_arc: bool,
    sweep: bool,
    end: (f32, f32),
    out: &mut Vec<Cmd>,
) {
    let (x1, y1) = start;
    let (x2, y2) = end;
    if (x1 - x2).abs() < 1e-6 && (y1 - y2).abs() < 1e-6 {
        return;
    }
    let mut rx = rx_in.abs();
    let mut ry = ry_in.abs();
    if rx < 1e-6 || ry < 1e-6 {
        out.push(Cmd::Line(x2, y2));
        return;
    }
    let phi = rotation_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx2 = (x1 - x2) / 2.0;
    let dy2 = (y1 - y2) / 2.0;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;
    let mut rx2 = rx * rx;
    let mut ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let lambda = x1p2 / rx2 + y1p2 / ry2;
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
        rx2 = rx * rx;
        ry2 = ry * ry;
    }
    let numer = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let denom = rx2 * y1p2 + ry2 * x1p2;
    let mut coef = if denom > 0.0 {
        (numer / denom).sqrt()
    } else {
        0.0
    };
    if large_arc == sweep {
        coef = -coef;
    }
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);
    let cx = cos_phi * cxp - sin_phi * cyp + (x1 + x2) / 2.0;
    let cy = sin_phi * cxp + cos_phi * cyp + (y1 + y2) / 2.0;

    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        let dot = ux * vx + uy * vy;
        let len = (ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt();
        let mut a = (dot / len.max(1e-12)).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            a = -a;
        }
        a
    };
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;
    let theta1 = angle(1.0, 0.0, ux, uy);
    let mut dtheta = angle(ux, uy, vx, vy);
    let tau = std::f32::consts::TAU;
    if !sweep && dtheta > 0.0 {
        dtheta -= tau;
    } else if sweep && dtheta < 0.0 {
        dtheta += tau;
    }
    let segments = ((dtheta.abs() / (std::f32::consts::FRAC_PI_2)).ceil()).max(1.0) as usize;
    let delta = dtheta / segments as f32;
    let t = 4.0 / 3.0 * (delta / 4.0).tan();
    let mut theta = theta1;
    for _ in 0..segments {
        let theta2 = theta + delta;
        let (s1, c1) = theta.sin_cos();
        let (s2, c2) = theta2.sin_cos();
        let point = |ux2: f32, uy2: f32| -> (f32, f32) {
            (
                cos_phi * (rx * ux2) - sin_phi * (ry * uy2) + cx,
                sin_phi * (rx * ux2) + cos_phi * (ry * uy2) + cy,
            )
        };
        let c1p = point(c1 - t * s1, s1 + t * c1);
        let c2p = point(c2 + t * s2, s2 - t * c2);
        let ep = point(c2, s2);
        out.push(Cmd::Cubic(c1p.0, c1p.1, c2p.0, c2p.1, ep.0, ep.1));
        theta = theta2;
    }
}
