use statwisp::settings::Skin;

#[derive(Clone)]
pub(in crate::desktop) struct Palette {
    pub background: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub upload: u32,
    pub levels: [u32; 4],
    pub idle: u32,
    pub control: u32,
    pub hover: u32,
    pub pressed: u32,
    pub selection: u32,
    pub selection_hover: u32,
    pub accent_hover: u32,
    pub accent_pressed: u32,
    pub menu: u32,
    pub menu_border: u32,
    pub menu_hover: u32,
    pub danger: u32,
}

impl Palette {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub fn for_taskbar(skin: Skin, light: bool) -> Self {
        let mut palette = Self::for_skin(skin).clone();
        if light {
            palette.text = 0x15191e;
            palette.muted = 0x404955;
            palette.idle = 0xc1c7cc;
            match skin {
                Skin::Classic => {
                    palette.levels = [0x008266, 0x547809, 0xb56500, 0xc42b1c];
                    palette.accent = palette.levels[0];
                    palette.upload = 0x175fa9;
                }
                Skin::Graphite => {
                    palette.levels = [0x606872, 0x49515b, 0x313941, 0x15191e];
                    palette.accent = palette.muted;
                    palette.upload = palette.muted;
                }
            }
        } else if skin == Skin::Graphite {
            palette.idle = 0x46494d;
            palette.levels = [0x939ba4, 0xabb3bc, 0xc3cad2, 0xeff3f8];
        }
        palette
    }

    pub fn segment(&self, index: u8, step: u8, lit: u8) -> u32 {
        match (index + step - 1).min(lit) {
            _ if index > lit => self.idle,
            10 => self.levels[3],
            8..=9 => self.levels[2],
            6..=7 => self.levels[1],
            _ => self.levels[0],
        }
    }

    pub fn for_skin(skin: Skin) -> &'static Self {
        match skin {
            Skin::Classic => &CLASSIC,
            Skin::Graphite => &GRAPHITE,
        }
    }
}

const CLASSIC: Palette = Palette {
    background: 0x0f1826,
    border: 0x344559,
    text: 0xf3f8ff,
    muted: 0xb1c1d5,
    accent: 0x64ecc1,
    upload: 0x92c0ff,
    levels: [0x64ecc1, 0xc6ed68, 0xffbc49, 0xff685c],
    idle: 0x293a4c,
    control: 0x253549,
    hover: 0x384f68,
    pressed: 0x445f7a,
    selection: 0x154338,
    selection_hover: 0x205947,
    accent_hover: 0x97f5d6,
    accent_pressed: 0x4accaa,
    menu: 0x19283a,
    menu_border: 0x486077,
    menu_hover: 0x354d66,
    danger: 0xffacac,
};

const GRAPHITE: Palette = Palette {
    background: 0x17191c,
    border: 0x373b40,
    text: 0xcaced2,
    muted: 0xa5aab0,
    accent: 0xb6bfc6,
    upload: 0xabb3ba,
    levels: [0x737e85, 0x838e95, 0x939da3, 0xa8b1b7],
    idle: 0x303439,
    control: 0x2b2f33,
    hover: 0x383d42,
    pressed: 0x464b51,
    selection: 0x424b52,
    selection_hover: 0x4b555c,
    accent_hover: 0xcbd2d7,
    accent_pressed: 0x98a4ad,
    menu: 0x222529,
    menu_border: 0x474d53,
    menu_hover: 0x3d4349,
    danger: 0xd9acac,
};
