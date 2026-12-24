//! Générateur déterministe des icônes Lucide pour le prototype natif.
//!
//! Source unique : les fichiers SVG officiels `lucide-static@1.94.0` vendorisés
//! dans `assets/icons/lucide/`. Le build convertit un sous-ensemble strict
//! (`path`, `rect`, `circle`, `line`) en une table Rust statique de commandes
//! vectorielles (`Move`, `Line`, `Cubic`, `Close`). Aucun parseur SVG ni
//! framework n'est embarqué dans l'application.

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
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let icon_dir = manifest_dir.join("assets/icons/lucide");
    let mut entries: Vec<_> = fs::read_dir(&icon_dir)
        .expect("dossier des icônes Lucide introuvable")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("svg"))
        .collect();
    entries.sort_by_key(|e| e.file_name());

    let mut out = String::from("// @generated par build.rs depuis assets/icons/lucide/*.svg (Lucide 1.94.0).\n");
    out.push_str("// Ne pas modifier à la main.\n");
    out.push_str("pub static LUCIDE_ICONS: &[(&str, &[IconCmd])] = &[\n");

    for entry in entries {
        let path = entry.path();
        println!("cargo:rerun-if-changed={}", path.display());
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("nom d'icône invalide");
        let svg = fs::read_to_string(&path).expect("lecture SVG impossible");
        let cmds = parse_svg(&svg).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        if cmds.is_empty() {
            panic!("{}: aucune géométrie trouvée", path.display());
        }
        let _ = writeln!(out, "    (\"{name}\", &[");
        for cmd in &cmds {
            match cmd {
                Cmd::Move(x, y) => {
                    let _ = writeln!(out, "        IconCmd::Move({x:.4}, {y:.4}),");
                }
                Cmd::Line(x, y) => {
                    let _ = writeln!(out, "        IconCmd::Line({x:.4}, {y:.4}),");
                }
                Cmd::Cubic(a, b, c, d, e, f) => {
                    let _ = writeln!(
                        out,
                        "        IconCmd::Cubic({a:.4}, {b:.4}, {c:.4}, {d:.4}, {e:.4}, {f:.4}),"
                    );
                }
                Cmd::Close => out.push_str("        IconCmd::Close,\n"),
            }
        }
        out.push_str("    ]),\n");
    }
    out.push_str("];\n");

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR absent");
    fs::write(Path::new(&out_dir).join("lucide_icons.rs"), out).expect("écriture table icônes");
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
    let pat = format!("{name}=\"");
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

fn push_rect(cmds: &mut Vec<Cmd>, x: f32, y: f32, w: f32, h: f32, rx: Option<f32>, ry: Option<f32>) {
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
    if rx <= 0.0 || ry <= 0.0 {
        cmds.push(Cmd::Move(x, y));
        cmds.push(Cmd::Line(x + w, y));
        cmds.push(Cmd::Line(x + w, y + h));
        cmds.push(Cmd::Line(x, y + h));
        cmds.push(Cmd::Close);
        return;
    }
    const K: f32 = 0.552_284_8;
    let (kx, ky) = (rx * K, ry * K);
    cmds.push(Cmd::Move(x + rx, y));
    cmds.push(Cmd::Line(x + w - rx, y));
    cmds.push(Cmd::Cubic(x + w - rx + kx, y, x + w, y + ry - ky, x + w, y + ry));
    cmds.push(Cmd::Line(x + w, y + h - ry));
    cmds.push(Cmd::Cubic(x + w, y + h - ry + ky, x + w - rx + kx, y + h, x + w - rx, y + h));
    cmds.push(Cmd::Line(x + rx, y + h));
    cmds.push(Cmd::Cubic(x + rx - kx, y + h, x, y + h - ry + ky, x, y + h - ry));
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
    prev_cmd: Option<char>,
    cur: (f32, f32),
    start: (f32, f32),
    last_ctrl: Option<(f32, f32)>,
}

impl<'a> PathParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src: src.as_bytes(),
            pos: 0,
            prev_cmd: None,
            cur: (0.0, 0.0),
            start: (0.0, 0.0),
            last_ctrl: None,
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
        if matches!(self.src.get(self.pos), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.src.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while matches!(self.src.get(self.pos), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let text = std::str::from_utf8(&self.src[start..self.pos]).map_err(|_| "UTF-8 invalide".to_string())?;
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
                    self.last_ctrl = None;
                    self.prev_cmd = Some(c);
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
                        self.last_ctrl = None;
                    }
                    self.prev_cmd = Some(c);
                    cmd = None;
                }
                'H' | 'h' => {
                    let relative = c == 'h';
                    while self.has_number() {
                        let x = self.number()?;
                        let nx = if relative { self.cur.0 + x } else { x };
                        self.cur = (nx, self.cur.1);
                        out.push(Cmd::Line(self.cur.0, self.cur.1));
                        self.last_ctrl = None;
                    }
                    self.prev_cmd = Some(c);
                    cmd = None;
                }
                'V' | 'v' => {
                    let relative = c == 'v';
                    while self.has_number() {
                        let y = self.number()?;
                        let ny = if relative { self.cur.1 + y } else { y };
                        self.cur = (self.cur.0, ny);
                        out.push(Cmd::Line(self.cur.0, self.cur.1));
                        self.last_ctrl = None;
                    }
                    self.prev_cmd = Some(c);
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
                        self.last_ctrl = Some((x2, y2));
                        self.cur = (x, y);
                    }
                    self.prev_cmd = Some(c);
                    cmd = None;
                }
                'S' | 's' => {
                    let relative = c == 's';
                    while self.has_number() {
                        let (x2, y2) = (self.number()?, self.number()?);
                        let (x, y) = (self.number()?, self.number()?);
                        let (x2, y2, x, y) = if relative {
                            (
                                self.cur.0 + x2,
                                self.cur.1 + y2,
                                self.cur.0 + x,
                                self.cur.1 + y,
                            )
                        } else {
                            (x2, y2, x, y)
                        };
                        let (x1, y1) = match (self.prev_cmd, self.last_ctrl) {
                            (Some(p), Some(ctrl)) if matches!(p, 'C' | 'c' | 'S' | 's') => {
                                (2.0 * self.cur.0 - ctrl.0, 2.0 * self.cur.1 - ctrl.1)
                            }
                            _ => self.cur,
                        };
                        out.push(Cmd::Cubic(x1, y1, x2, y2, x, y));
                        self.last_ctrl = Some((x2, y2));
                        self.cur = (x, y);
                    }
                    self.prev_cmd = Some(c);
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
                        arc_to_cubics(
                            self.cur,
                            rx,
                            ry,
                            rot,
                            large,
                            sweep,
                            end,
                            out,
                        );
                        self.cur = end;
                        self.last_ctrl = None;
                    }
                    self.prev_cmd = Some(c);
                    cmd = None;
                }
                'Z' | 'z' => {
                    out.push(Cmd::Close);
                    self.cur = self.start;
                    self.last_ctrl = None;
                    self.prev_cmd = Some(c);
                    cmd = None;
                }
                other => return Err(format!("commande SVG non prise en charge : {other}")),
            }
            if cmd.is_none() {
                if self.peek_letter().is_none() {
                    break;
                }
            }
        }
        Ok(())
    }
}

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
    let mut coef = if denom > 0.0 { (numer / denom).sqrt() } else { 0.0 };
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
