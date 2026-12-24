#![cfg_attr(any(target_os = "none", wp2_sim), no_main, cfg_attr(target_os = "none", no_std))]

#[cfg(not(any(target_os = "none", wp2_sim)))]
fn main() {}

#[cfg(any(target_os = "none", wp2_sim))]
mod app {
    use cmf_wp2_app::{Api, BUTTON, CROWN, PAUSE, RESUME, TOUCH_DOWN};
    use cmf_wp2_ui::color::{rgb565, BLACK, Rgb, WHITE};
    use cmf_wp2_ui::draw::{arc, disc, line, ring, rrect};
    use cmf_wp2_ui::font::centre;
    use cmf_wp2_ui::haptic::{self, Motor};
    use cmf_wp2_ui::text::{big, big_width};
    use cmf_wp2_ui::{C, Surface};

    cmf_wp2_app::entry!(main);

    const MAGIC: &[u8; 4] = b"FX01";
    const DEFAULT_SAVED: u32 = 535_600;
    const DEFAULT_GOAL: u32 = 1_600_000;
    const ANIM_MS: u32 = 65;

    const W: u16 = 0xFFFF;
    const SOFT: u16 = rgb565(0xC8, 0xC8, 0xC8);
    const GREY: u16 = rgb565(0x8A, 0x8A, 0x8A);
    const CARD: Rgb = Rgb(0x22, 0x22, 0x26);
    const TRACK: Rgb = Rgb(0x1E, 0x1E, 0x24);
    const RED: Rgb = Rgb(0xD7, 0x19, 0x21);
    const BLUE: Rgb = Rgb(0x3B, 0x9E, 0xFF);
    const GREEN: Rgb = Rgb(0x25, 0xD3, 0x66);
    const AMBER: Rgb = Rgb(0xF5, 0xB8, 0x18);

    // Палитра чёрной FX37s (графитовый металлик + хром + оптика)
    const STAND_RING: Rgb = Rgb(0x26, 0x2A, 0x34);
    const BODY_DARK: Rgb = Rgb(0x16, 0x18, 0x1E);
    const BODY_MID: Rgb = Rgb(0x26, 0x2A, 0x34);
    const BODY_TOP: Rgb = Rgb(0x38, 0x3E, 0x4C);
    const GLASS_COL: Rgb = Rgb(0x0D, 0x12, 0x1A);
    const CHROME: Rgb = Rgb(0xB8, 0xC2, 0xD0);
    const RAIL_COL: Rgb = Rgb(0xD0, 0xD8, 0xE2);
    const GRILLE_COL: Rgb = Rgb(0x10, 0x12, 0x16);
    const TIRE_COL: Rgb = Rgb(0x12, 0x13, 0x17);
    const RIM_COL: Rgb = Rgb(0xC2, 0xCA, 0xD6);
    const XENON: Rgb = Rgb(0xE0, 0xF4, 0xFF);
    const FOG_COL: Rgb = Rgb(0xFF, 0xEC, 0xB8);
    const TAIL_COL: Rgb = Rgb(0xEE, 0x1E, 0x28);

    const PRESETS: [u32; 4] = [1_000, 5_000, 10_000, 50_000];
    const PRESET_LABELS: [&str; 4] = ["1к", "5к", "10к", "50к"];

    const SIN64: [i32; 65] = [
        0, 25, 50, 75, 100, 125, 150, 175, 200, 224, 249, 273, 297, 321, 345, 368,
        392, 415, 438, 460, 483, 505, 527, 548, 569, 590, 610, 630, 650, 669, 688, 706,
        724, 742, 759, 776, 792, 807, 822, 837, 851, 865, 878, 890, 902, 913, 924, 934,
        944, 953, 962, 970, 977, 984, 990, 996, 1001, 1006, 1010, 1014, 1017, 1019, 1021, 1023, 1024,
    ];

    fn sin_fp(a: u8) -> i32 {
        let q = a >> 6;
        let i = (a & 63) as usize;
        match q {
            0 => SIN64[i],
            1 => SIN64[64 - i],
            2 => -SIN64[i],
            _ => -SIN64[64 - i],
        }
    }

    fn cos_fp(a: u8) -> i32 {
        sin_fp(a.wrapping_add(64))
    }

    #[derive(Clone, Copy)]
    struct Dot(&'static Api);

    impl Surface for Dot {
        fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u16) {
            let mut a = self.0;
            Surface::rect(&mut a, x, y, w, h, c);
        }

        fn text(&mut self, x: i32, y: i32, s: &str, c: u16) {
            cmf_wp2_ui::font::draw(self, x, y, s, c);
        }
    }

    struct Buf<const N: usize> {
        b: [u8; N],
        n: usize,
    }

    impl<const N: usize> Buf<N> {
        fn new() -> Self {
            Self { b: [0; N], n: 0 }
        }

        fn push_str(&mut self, s: &str) {
            let bytes = s.as_bytes();
            let k = bytes.len().min(N - self.n);
            self.b[self.n..self.n + k].copy_from_slice(&bytes[..k]);
            self.n += k;
        }

        fn push_u32(&mut self, mut v: u32) {
            if v == 0 {
                self.push_str("0");
                return;
            }
            let mut tmp = [0u8; 10];
            let mut i = 0;
            while v > 0 {
                tmp[i] = b'0' + (v % 10) as u8;
                v /= 10;
                i += 1;
            }
            while i > 0 {
                i -= 1;
                if self.n < N {
                    self.b[self.n] = tmp[i];
                    self.n += 1;
                }
            }
        }

        fn push_k(&mut self, rubles: u32, unit: &str) {
            let tenths = rubles / 100;
            let whole = tenths / 10;
            let frac = tenths % 10;
            self.push_u32(whole);
            if frac != 0 {
                self.push_str(".");
                self.push_u32(frac);
            }
            self.push_str(unit);
        }

        fn as_str(&self) -> &str {
            core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
        }
    }

    /// Заливка треугольника горизонтальными сканлайнами (целочисленная, без FPU).
    fn fill_tri(s: &mut Dot, mut a: (i32, i32), mut b: (i32, i32), mut c: (i32, i32), col: u16) {
        if a.1 > b.1 { core::mem::swap(&mut a, &mut b); }
        if b.1 > c.1 { core::mem::swap(&mut b, &mut c); }
        if a.1 > b.1 { core::mem::swap(&mut a, &mut b); }
        let total_h = c.1 - a.1;
        if total_h <= 0 {
            return;
        }
        for y in a.1..=c.1 {
            let second = y > b.1 || b.1 == a.1;
            let seg_h = if second { c.1 - b.1 } else { b.1 - a.1 };
            if seg_h <= 0 {
                continue;
            }
            let x_ac = a.0 + (c.0 - a.0) * (y - a.1) / total_h;
            let x_ab = if second {
                b.0 + (c.0 - b.0) * (y - b.1) / seg_h
            } else {
                a.0 + (b.0 - a.0) * (y - a.1) / seg_h
            };
            let (x0, x1) = if x_ac < x_ab { (x_ac, x_ab) } else { (x_ab, x_ac) };
            Surface::rect(s, x0, y, (x1 - x0 + 1).max(1), 1, col);
        }
    }

    fn fill_quad(s: &mut Dot, p0: (i32, i32), p1: (i32, i32), p2: (i32, i32), p3: (i32, i32), col: u16) {
        fill_tri(s, p0, p1, p2, col);
        fill_tri(s, p0, p2, p3, col);
    }

    #[inline]
    fn proj(x: i32, y: i32, z: i32, sa: i32, ca: i32, cx: i32, base_y: i32) -> (i32, i32, i32) {
        let rx = (x * ca - z * sa) >> 10;
        let rz = (x * sa + z * ca) >> 10;
        let sx = cx + rx;
        let sy = base_y - y + ((rz * 250) >> 10);
        (sx, sy, rz)
    }

    fn shade(base: Rgb, boost: i32) -> u16 {
        let r = (base.0 as i32 + boost).clamp(0, 255) as u8;
        let g = (base.1 as i32 + boost).clamp(0, 255) as u8;
        let b = (base.2 as i32 + boost).clamp(0, 255) as u8;
        rgb565(r, g, b)
    }

    #[derive(Clone, Copy)]
    enum Prim {
        Quad { p: [(i32, i32); 4], col: u16, edge: Option<Rgb>, z: i32 },
        Wheel { x: i32, y: i32, z: i32 },
        Line { a: (i32, i32), b: (i32, i32), col: Rgb, w: i32, z: i32 },
    }

    impl Prim {
        fn z(&self) -> i32 {
            match *self {
                Prim::Quad { z, .. } | Prim::Wheel { z, .. } | Prim::Line { z, .. } => z,
            }
        }
    }

    /// Сплошная 3D Infiniti FX37s на вращающемся стенде.
    fn draw_turntable_fx37s(s: &mut Dot, cx: i32, base_y: i32, angle: u8, accent: Rgb) {
        let sa = sin_fp(angle);
        let ca = cos_fp(angle);

        // 1. Вращающийся подиум (эллипс + 4 акцентные метки)
        let r_stand = 82;
        let mut prev = proj(r_stand, 0, 0, sa, ca, cx, base_y);
        for i in 1..=20u8 {
            let a = (i as u32 * 256 / 20) as u8;
            let px = (r_stand * cos_fp(a)) >> 10;
            let pz = (r_stand * sin_fp(a)) >> 10;
            let cur = proj(px, 0, pz, sa, ca, cx, base_y);
            let col = if i % 5 == 0 { accent } else { STAND_RING };
            line(s, prev.0, prev.1, cur.0, cur.1, 2, col, BLACK);
            prev = cur;
        }

        let mut prims: [Prim; 96] = [Prim::Wheel { x: 0, y: 0, z: 0 }; 96];
        let mut n = 0usize;

        let mut push_quad = |a: (i32, i32, i32), b: (i32, i32, i32), c: (i32, i32, i32), d: (i32, i32, i32), col: u16, edge: Option<Rgb>, z_bias: i32| {
            if n < prims.len() {
                let z = (a.2 + b.2 + c.2 + d.2) / 4 + z_bias;
                prims[n] = Prim::Quad { p: [(a.0, a.1), (b.0, b.1), (c.0, c.1), (d.0, d.1)], col, edge, z };
                n += 1;
            }
        };

        let mut push_line = |a: (i32, i32, i32), b: (i32, i32, i32), col: Rgb, w: i32, z_bias: i32| {
            if n < prims.len() {
                let z = (a.2 + b.2) / 2 + z_bias;
                prims[n] = Prim::Line { a: (a.0, a.1), b: (b.0, b.1), col, w, z };
                n += 1;
            }
        };

        // 2. Нижний корпус FX37s (6 сечений от кормы к носу: x, y_low, w_low, y_mid, w_mid)
        const BODY: [(i32, i32, i32, i32, i32); 6] = [
            (-68, 13, 24, 27, 26), // задний бампер
            (-58, 10, 29, 30, 31), // задние фонари / крыло
            (-26, 10, 31, 31, 32), // задняя дверь / мощные арки
            (18,  10, 31, 31, 32), // передняя дверь / стойка
            (54,  11, 29, 28, 30), // передние крылья / фары
            (72,  12, 23, 24, 24), // нос / решётка
        ];

        let mut bl = [(0, 0, 0); 6];
        let mut br = [(0, 0, 0); 6];
        let mut ml = [(0, 0, 0); 6];
        let mut mr = [(0, 0, 0); 6];
        for i in 0..6 {
            let (x, yl, wl, ym, wm) = BODY[i];
            bl[i] = proj(x, yl, -wl, sa, ca, cx, base_y);
            br[i] = proj(x, yl,  wl, sa, ca, cx, base_y);
            ml[i] = proj(x, ym, -wm, sa, ca, cx, base_y);
            mr[i] = proj(x, ym,  wm, sa, ca, cx, base_y);
        }

        // Боковины кузова (левая и правая) + капот / верхняя кромка
        for i in 0..5 {
            let side_l = shade(BODY_MID, (ml[i].2 + ml[i + 1].2) / 8);
            let side_r = shade(BODY_MID, (mr[i].2 + mr[i + 1].2) / 8);
            push_quad(bl[i], bl[i + 1], ml[i + 1], ml[i], side_l, None, 0);
            push_quad(br[i], br[i + 1], mr[i + 1], mr[i], side_r, None, 0);
            // Верхняя плоскость (капот и плечевая линия)
            let top_c = shade(BODY_TOP, if i >= 3 { 12 } else { 4 });
            push_quad(ml[i], ml[i + 1], mr[i + 1], mr[i], top_c, None, 1);
        }
        // Задняя и передняя панели
        push_quad(bl[0], br[0], mr[0], ml[0], shade(BODY_DARK, 8), None, 0);
        push_quad(bl[5], br[5], mr[5], ml[5], shade(BODY_DARK, 12), None, 0);

        // 3. Купеобразная кабина FX37s (смещена назад, длинный капот спереди)
        // [0] низ заднего стекла, [1] задний край крыши, [2] пик крыши, [3] верх лобового, [4] низ лобового
        const CAB: [(i32, i32, i32); 5] = [
            (-56, 30, 27),
            (-34, 44, 21),
            (-10, 46, 21),
            (12,  44, 21),
            (30,  31, 27),
        ];
        let mut cl = [(0, 0, 0); 5];
        let mut cr = [(0, 0, 0); 5];
        for i in 0..5 {
            let (x, y, w) = CAB[i];
            cl[i] = proj(x, y, -w, sa, ca, cx, base_y);
            cr[i] = proj(x, y,  w, sa, ca, cx, base_y);
        }

        // Лобовое стекло, крыша, заднее стекло
        push_quad(cl[3], cl[4], cr[4], cr[3], shade(GLASS_COL, 10), Some(CHROME), 3);
        push_quad(cl[1], cl[2], cr[2], cr[1], shade(BODY_TOP, 16), None, 3);
        push_quad(cl[2], cl[3], cr[3], cr[2], shade(BODY_TOP, 18), None, 3);
        push_quad(cl[0], cl[1], cr[1], cr[0], shade(GLASS_COL, 6), Some(CHROME), 3);

        // Боковые стёкла (фирменная дуга FX37s с хромированной окантовкой)
        let mid_l = proj(-10, 31, -29, sa, ca, cx, base_y);
        let mid_r = proj(-10, 31,  29, sa, ca, cx, base_y);
        push_quad(cl[0], mid_l, cl[2], cl[1], shade(GLASS_COL, 8), Some(CHROME), 2);
        push_quad(mid_l, cl[4], cl[3], cl[2], shade(GLASS_COL, 12), Some(CHROME), 2);
        push_quad(cr[0], mid_r, cr[2], cr[1], shade(GLASS_COL, 8), Some(CHROME), 2);
        push_quad(mid_r, cr[4], cr[3], cr[2], shade(GLASS_COL, 12), Some(CHROME), 2);

        // Серебристые рейлинги на крыше (как на фото)
        for sign in [-1, 1] {
            let r0 = proj(-34, 46, sign * 19, sa, ca, cx, base_y);
            let r1 = proj(-10, 48, sign * 19, sa, ca, cx, base_y);
            let r2 = proj(10,  46, sign * 19, sa, ca, cx, base_y);
            push_line(r0, r1, RAIL_COL, 2, 6);
            push_line(r1, r2, RAIL_COL, 2, 6);
        }

        // 4. Фирменная решётка радиатора Infiniti + эмблема + фары + ПТФ
        let gl0 = proj(73, 15, -14, sa, ca, cx, base_y);
        let gr0 = proj(73, 15,  14, sa, ca, cx, base_y);
        let gr1 = proj(73, 23,  15, sa, ca, cx, base_y);
        let gl1 = proj(73, 23, -15, sa, ca, cx, base_y);
        push_quad(gl0, gr0, gr1, gl1, GRILLE_COL.rgb565(), Some(CHROME), 5);
        // Хромированная полоса и эмблема в центре решётки
        let em_l = proj(74, 19, -5, sa, ca, cx, base_y);
        let em_r = proj(74, 19,  5, sa, ca, cx, base_y);
        push_line(em_l, em_r, WHITE, 2, 7);

        // Хищные ксеноновые фары (заходят на крылья) + ПТФ
        for sign in [-1, 1] {
            let hl_in = proj(71, 22, sign * 16, sa, ca, cx, base_y);
            let hl_out = proj(58, 25, sign * 29, sa, ca, cx, base_y);
            push_line(hl_in, hl_out, XENON, 4, 6);
            let fog = proj(72, 14, sign * 20, sa, ca, cx, base_y);
            push_line(fog, (fog.0 + 1, fog.1, fog.2), FOG_COL, 3, 6);
            // Боковая «жабра» на переднем крыле
            let g0 = proj(30, 17, sign * 33, sa, ca, cx, base_y);
            let g1 = proj(30, 24, sign * 33, sa, ca, cx, base_y);
            push_line(g0, g1, CHROME, 2, 4);
        }

        // 5. Задние красные LED-фонари (огибают углы кормы, как на фото)
        for sign in [-1, 1] {
            let tl_in = proj(-68, 25, sign * 12, sa, ca, cx, base_y);
            let tl_out = proj(-60, 27, sign * 30, sa, ca, cx, base_y);
            push_line(tl_in, tl_out, TAIL_COL, 4, 6);
        }
        // Хромированная планка багажника
        let tr_l = proj(-69, 23, -10, sa, ca, cx, base_y);
        let tr_r = proj(-69, 23,  10, sa, ca, cx, base_y);
        push_line(tr_l, tr_r, CHROME, 2, 6);

        // 6. Четыре 21" колеса
        for &(wx, wy, wz) in &[(-42, 12, -30), (-42, 12, 30), (42, 12, -30), (42, 12, 30)] {
            if n < prims.len() {
                let p = proj(wx, wy, wz, sa, ca, cx, base_y);
                prims[n] = Prim::Wheel { x: p.0, y: p.1, z: p.2 + 4 };
                n += 1;
            }
        }

        // Сортировка по глубине (дальние -> ближние)
        for i in 1..n {
            let mut j = i;
            while j > 0 && prims[j].z() < prims[j - 1].z() {
                prims.swap(j, j - 1);
                j -= 1;
            }
        }

        // Отрисовка всех примитивов
        for p in &prims[..n] {
            match *p {
                Prim::Quad { p: q, col, edge, .. } => {
                    fill_quad(s, q[0], q[1], q[2], q[3], col);
                    if let Some(ec) = edge {
                        line(s, q[0].0, q[0].1, q[1].0, q[1].1, 1, ec, BLACK);
                        line(s, q[1].0, q[1].1, q[2].0, q[2].1, 1, ec, BLACK);
                        line(s, q[2].0, q[2].1, q[3].0, q[3].1, 1, ec, BLACK);
                        line(s, q[3].0, q[3].1, q[0].0, q[0].1, 1, ec, BLACK);
                    }
                }
                Prim::Line { a, b, col, w, .. } => {
                    line(s, a.0, a.1, b.0, b.1, w, col, BLACK);
                }
                Prim::Wheel { x, y, .. } => {
                    disc(s, x, y, 12, TIRE_COL, BLACK);
                    ring(s, x, y, 5, 9, RIM_COL, TIRE_COL);
                    disc(s, x, y, 3, CHROME, TIRE_COL);
                }
            }
        }
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Screen {
        Main,
        Adjust { add: bool },
    }

    struct State {
        saved: u32,
        goal: u32,
        delta: u32,
        angle: u8,
        screen: Screen,
    }

    impl State {
        fn load(api: &Api) -> Self {
            let mut buf = [0u8; 16];
            let n = api.load(&mut buf);
            let (saved, goal) = if n >= 12 && &buf[0..4] == MAGIC {
                let s = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
                let g = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]).max(1_000);
                (s, g)
            } else {
                (DEFAULT_SAVED, DEFAULT_GOAL)
            };
            Self { saved, goal, delta: 5_000, angle: 30, screen: Screen::Main }
        }

        fn save(&self, api: &Api) {
            let mut buf = [0u8; 12];
            buf[0..4].copy_from_slice(MAGIC);
            buf[4..8].copy_from_slice(&self.saved.to_le_bytes());
            buf[8..12].copy_from_slice(&self.goal.to_le_bytes());
            let _ = api.save(&buf);
        }

        fn accent(&self) -> Rgb {
            if self.saved >= self.goal {
                GREEN
            } else if self.saved * 2 >= self.goal {
                AMBER
            } else {
                BLUE
            }
        }

        fn draw(&self, api: &'static Api) {
            let mut s = Dot(api);
            Surface::rect(&mut s, 0, 0, 466, 466, 0);
            match self.screen {
                Screen::Main => self.draw_main(&mut s),
                Screen::Adjust { add } => self.draw_adjust(&mut s, add),
            }
            api.show();
        }

        /// Быстрая перерисовка только области со стендом.
        fn draw_car_frame(&self, api: &'static Api) {
            let mut s = Dot(api);
            Surface::rect(&mut s, C - 96, 80, 192, 96, 0);
            draw_turntable_fx37s(&mut s, C, 146, self.angle, self.accent());
            api.show();
        }

        fn draw_main(&self, s: &mut Dot) {
            let saved_h = self.saved / 100;
            let goal_h = (self.goal / 100).max(1);
            let sweep = (saved_h.min(goal_h) * 65536) / goal_h;
            let accent = self.accent();

            arc(s, C, C, 204, 220, 49152, sweep, accent, Some(TRACK), BLACK);
            centre(s, C, 54, "FX37S", accent.rgb565());

            draw_turntable_fx37s(s, C, 146, self.angle, accent);

            let mut big_b = Buf::<16>::new();
            big_b.push_k(self.saved, "k");
            let big_s = big_b.as_str();
            let scale = if big_s.len() > 6 { 4 } else { 5 };
            let bw = big_width(big_s, scale);
            big(s, C - bw / 2, 182, big_s, scale, W);

            let pct10 = (saved_h * 1000 + goal_h / 2) / goal_h;
            let mut sub = Buf::<40>::new();
            sub.push_u32(pct10 / 10);
            sub.push_str(".");
            sub.push_u32(pct10 % 10);
            sub.push_str("%  из ");
            sub.push_k(self.goal, "к");
            centre(s, C, 236, sub.as_str(), SOFT);

            let mut rem = Buf::<40>::new();
            if self.saved >= self.goal {
                rem.push_str("Цель достигнута!");
            } else {
                rem.push_str("Осталось ");
                rem.push_k(self.goal - self.saved, "к");
            }
            centre(s, C, 264, rem.as_str(), GREY);

            let (lx, rx, by) = (C - 64, C + 64, 342);
            disc(s, lx, by, 32, CARD, BLACK);
            Surface::rect(s, lx - 12, by - 2, 24, 4, W);

            disc(s, rx, by, 32, accent, BLACK);
            Surface::rect(s, rx - 12, by - 2, 24, 4, 0);
            Surface::rect(s, rx - 2, by - 12, 4, 24, 0);
        }

        fn draw_adjust(&self, s: &mut Dot, add: bool) {
            let accent = if add { GREEN } else { RED };
            centre(s, C, 62, if add { "Пополнить" } else { "Списать" }, accent.rgb565());

            let mut d = Buf::<16>::new();
            d.push_str(if add { "+" } else { "-" });
            d.push_k(self.delta, "k");
            let ds = d.as_str();
            let bw = big_width(ds, 5);
            big(s, C - bw / 2, 108, ds, 5, W);
            centre(s, C, 166, "Колёсико: +-1к", GREY);

            for i in 0..4 {
                let (x, y) = (if i % 2 == 0 { C - 122 } else { C + 8 }, if i < 2 { 204 } else { 260 });
                let active = self.delta == PRESETS[i];
                let fill = if active { WHITE } else { CARD };
                let ink = if active { 0 } else { W };
                rrect(s, x, y, 114, 46, 23, fill, BLACK);
                centre(s, x + 57, y + 13, PRESET_LABELS[i], ink);
            }

            rrect(s, C - 118, 332, 110, 52, 26, CARD, BLACK);
            centre(s, C - 63, 348, "Отмена", SOFT);

            rrect(s, C + 8, 332, 110, 52, 26, accent, BLACK);
            centre(s, C + 63, 348, "OK", 0);
        }
    }

    fn main(api: &'static Api) -> i32 {
        api.own_back(true);
        api.status_bar(false);
        let _ = api.whole_frames(true);

        let mut st = State::load(api);
        let mut motor = Motor::new(api);
        let mut next_frame = api.now().wrapping_add(ANIM_MS);
        st.draw(api);

        loop {
            let now = api.now();
            let anim_wait = if st.screen == Screen::Main {
                let rem = next_frame.wrapping_sub(now);
                if rem == 0 || rem > ANIM_MS {
                    st.angle = st.angle.wrapping_add(3);
                    st.draw_car_frame(api);
                    next_frame = now.wrapping_add(ANIM_MS);
                    ANIM_MS
                } else {
                    rem
                }
            } else {
                u32::MAX
            };

            let wait = motor.wait().unwrap_or(u32::MAX).min(anim_wait);
            let e = api.event(wait);
            motor.update();
            let Some(e) = e else { continue };

            match e.kind {
                BUTTON => {
                    motor.off();
                    match st.screen {
                        Screen::Main => {
                            st.save(api);
                            return 0;
                        }
                        Screen::Adjust { .. } => {
                            st.screen = Screen::Main;
                            next_frame = api.now().wrapping_add(ANIM_MS);
                            st.draw(api);
                        }
                    }
                }
                PAUSE => {
                    motor.off();
                    st.save(api);
                    loop {
                        match api.event(u32::MAX) {
                            Some(ev) if ev.kind == RESUME => {
                                next_frame = api.now().wrapping_add(ANIM_MS);
                                st.draw(api);
                                break;
                            }
                            Some(ev) if ev.kind == BUTTON => return 0,
                            _ => {}
                        }
                    }
                }
                CROWN => {
                    if let Screen::Adjust { .. } = st.screen {
                        let step = (e.delta as i32).clamp(-10, 10) * 1_000;
                        let next = (st.delta as i32 + step).clamp(1_000, 500_000) as u32;
                        if next != st.delta {
                            st.delta = next;
                            motor.play(haptic::TICK);
                            st.draw(api);
                        }
                    }
                }
                TOUCH_DOWN => {
                    let (x, y) = (e.x as i32, e.y as i32);
                    match st.screen {
                        Screen::Main => {
                            let (lx, rx, by) = (C - 64, C + 64, 342);
                            if (x - lx).pow(2) + (y - by).pow(2) <= 40 * 40 {
                                motor.play(haptic::TICK);
                                st.delta = 5_000;
                                st.screen = Screen::Adjust { add: false };
                                st.draw(api);
                            } else if (x - rx).pow(2) + (y - by).pow(2) <= 40 * 40 {
                                motor.play(haptic::TICK);
                                st.delta = 5_000;
                                st.screen = Screen::Adjust { add: true };
                                st.draw(api);
                            }
                        }
                        Screen::Adjust { add } => {
                            let mut handled = false;
                            for i in 0..4 {
                                let (bx, by) = (if i % 2 == 0 { C - 122 } else { C + 8 }, if i < 2 { 204 } else { 260 });
                                if (bx..bx + 114).contains(&x) && (by..by + 46).contains(&y) {
                                    st.delta = PRESETS[i];
                                    motor.play(haptic::TICK);
                                    st.draw(api);
                                    handled = true;
                                    break;
                                }
                            }
                            if handled {
                                continue;
                            }
                            if (324..394).contains(&y) {
                                if (C - 126..C - 4).contains(&x) {
                                    motor.play(haptic::TICK);
                                    st.screen = Screen::Main;
                                    next_frame = api.now().wrapping_add(ANIM_MS);
                                    st.draw(api);
                                } else if (C + 4..C + 126).contains(&x) {
                                    st.saved = if add {
                                        st.saved.saturating_add(st.delta)
                                    } else {
                                        st.saved.saturating_sub(st.delta)
                                    };
                                    st.save(api);
                                    motor.play(haptic::DONE);
                                    st.screen = Screen::Main;
                                    next_frame = api.now().wrapping_add(ANIM_MS);
                                    st.draw(api);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
}
