//! A protocol buffers writer and builders for the table of contents of an
//! APK set (`toc.pb`), with the field numbers [`crate::bundle`] reads.

/// One message being written.
#[derive(Clone, Debug, Default)]
pub struct Msg(pub Vec<u8>);

fn varint(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

impl Msg {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn int(mut self, field: u32, v: i64) -> Self {
        varint(&mut self.0, (field as u64) << 3);
        varint(&mut self.0, v as u64);
        self
    }

    pub fn bytes(mut self, field: u32, b: &[u8]) -> Self {
        varint(&mut self.0, ((field as u64) << 3) | 2);
        varint(&mut self.0, b.len() as u64);
        self.0.extend_from_slice(b);
        self
    }

    pub fn str(self, field: u32, s: &str) -> Self {
        self.bytes(field, s.as_bytes())
    }

    pub fn msg(self, field: u32, m: &Msg) -> Self {
        self.bytes(field, &m.0)
    }
}

/// The ABI alias of an ABI name.
pub fn abi_alias(abi: &str) -> i64 {
    match abi {
        "armeabi" => 1,
        "armeabi-v7a" => 2,
        "arm64-v8a" => 3,
        "x86" => 4,
        "x86_64" => 5,
        "mips" => 6,
        "mips64" => 7,
        "riscv64" => 8,
        _ => 0,
    }
}

/// `{ repeated T value = 1; repeated T alternatives = 2; }` of messages.
fn dim(values: &[Msg], alternatives: &[Msg]) -> Msg {
    let mut m = Msg::new();
    for v in values {
        m = m.msg(1, v);
    }
    for a in alternatives {
        m = m.msg(2, a);
    }
    m
}

pub fn abi_dim(values: &[&str], alternatives: &[&str]) -> Msg {
    let f =
        |v: &[&str]| -> Vec<Msg> { v.iter().map(|a| Msg::new().int(1, abi_alias(a))).collect() };
    dim(&f(values), &f(alternatives))
}

pub fn sdk_dim(values: &[i32], alternatives: &[i32]) -> Msg {
    let f = |v: &[i32]| -> Vec<Msg> {
        v.iter()
            .map(|s| Msg::new().msg(1, &Msg::new().int(1, *s as i64)))
            .collect()
    };
    dim(&f(values), &f(alternatives))
}

/// Densities in dpi (written as `density_dpi`).
pub fn density_dim(values: &[u32], alternatives: &[u32]) -> Msg {
    let f = |v: &[u32]| -> Vec<Msg> { v.iter().map(|d| Msg::new().int(2, *d as i64)).collect() };
    dim(&f(values), &f(alternatives))
}

pub fn language_dim(values: &[&str], alternatives: &[&str]) -> Msg {
    let mut m = Msg::new();
    for v in values {
        m = m.str(1, v);
    }
    for a in alternatives {
        m = m.str(2, a);
    }
    m
}

/// `ApkTargeting`.
#[derive(Clone, Debug, Default)]
pub struct ApkTargeting {
    pub abi: Option<Msg>,
    pub language: Option<Msg>,
    pub density: Option<Msg>,
    pub sdk: Option<Msg>,
}

impl ApkTargeting {
    pub fn build(&self) -> Msg {
        let mut m = Msg::new();
        for (f, v) in [
            (1, &self.abi),
            (3, &self.language),
            (4, &self.density),
            (5, &self.sdk),
        ] {
            if let Some(v) = v {
                m = m.msg(f, v);
            }
        }
        m
    }
}

/// One APK of a module.
#[derive(Clone, Debug)]
pub struct TocApk {
    pub path: String,
    pub split_id: String,
    pub master: bool,
    /// A standalone APK instead of a split.
    pub standalone: bool,
    pub targeting: ApkTargeting,
}

impl TocApk {
    pub fn master(path: &str) -> Self {
        Self {
            path: path.into(),
            split_id: String::new(),
            master: true,
            standalone: false,
            targeting: ApkTargeting::default(),
        }
    }

    pub fn split(path: &str, id: &str, targeting: ApkTargeting) -> Self {
        Self {
            path: path.into(),
            split_id: id.into(),
            master: false,
            standalone: false,
            targeting,
        }
    }

    pub fn standalone(path: &str, targeting: ApkTargeting) -> Self {
        Self {
            path: path.into(),
            split_id: String::new(),
            master: false,
            standalone: true,
            targeting,
        }
    }

    fn build(&self, asset: bool) -> Msg {
        let meta = Msg::new().str(1, &self.split_id).int(2, self.master as i64);
        let m = Msg::new()
            .msg(1, &self.targeting.build())
            .str(2, &self.path);
        if self.standalone {
            m.msg(4, &Msg::new())
        } else if asset {
            m.msg(7, &meta)
        } else {
            m.msg(3, &meta)
        }
    }
}

/// A module (`ApkSet`) or an asset pack (`AssetSliceSet`).
#[derive(Clone, Debug)]
pub struct TocModule {
    pub name: String,
    /// 1 install time, 2 on demand, 3 fast follow.
    pub delivery: i64,
    pub dependencies: Vec<String>,
    /// Required device features.
    pub features: Vec<String>,
    pub apks: Vec<TocApk>,
}

impl TocModule {
    pub fn new(name: &str, delivery: i64, apks: Vec<TocApk>) -> Self {
        Self {
            name: name.into(),
            delivery,
            dependencies: Vec::new(),
            features: Vec::new(),
            apks,
        }
    }

    fn build(&self, asset: bool) -> Msg {
        let mut meta = Msg::new().str(1, &self.name);
        if asset {
            meta = meta.int(4, self.delivery);
        } else {
            meta = meta.int(6, self.delivery);
            for d in &self.dependencies {
                meta = meta.str(4, d);
            }
            if !self.features.is_empty() {
                let mut t = Msg::new();
                for f in &self.features {
                    t = t.msg(2, &Msg::new().msg(1, &Msg::new().str(1, f)));
                }
                meta = meta.msg(5, &t);
            }
        }
        let mut m = Msg::new().msg(1, &meta);
        for a in &self.apks {
            m = m.msg(2, &a.build(asset));
        }
        m
    }
}

/// A variant and its targeting.
#[derive(Clone, Debug)]
pub struct TocVariant {
    pub number: u32,
    pub sdk: Msg,
    pub abi: Option<Msg>,
    pub density: Option<Msg>,
    pub modules: Vec<TocModule>,
}

impl TocVariant {
    fn build(&self) -> Msg {
        let mut t = Msg::new().msg(1, &self.sdk);
        if let Some(a) = &self.abi {
            t = t.msg(2, a);
        }
        if let Some(d) = &self.density {
            t = t.msg(3, d);
        }
        let mut m = Msg::new().msg(1, &t);
        for md in &self.modules {
            m = m.msg(2, &md.build(false));
        }
        m.int(3, self.number as i64)
    }
}

/// `toc.pb` of an APK set.
pub fn toc(package: &str, variants: &[TocVariant], asset_packs: &[TocModule]) -> Vec<u8> {
    let mut m = Msg::new();
    for v in variants {
        m = m.msg(1, &v.build());
    }
    for p in asset_packs {
        m = m.msg(3, &p.build(true));
    }
    m.str(4, package).0
}
