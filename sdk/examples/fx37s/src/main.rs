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
    const ANIM_MS: u32 = 60;

    const W: u16 = 0xFFFF;
    const SOFT: u16 = rgb565(0xC8, 0xC8, 0xC8);
    const GREY: u16 = rgb565(0x8A, 0x8A, 0x8A);
    const CARD: Rgb = Rgb(0x22, 0x22, 0x26);
    const TRACK: Rgb = Rgb(0x1E, 0x1E, 0x24);
    const RED: Rgb = Rgb(0xD7, 0x19, 0x21);
    const BLUE: Rgb = Rgb(0x3B, 0x9E, 0xFF);
    const GREEN: Rgb = Rgb(0x25, 0xD3, 0x66);
    const AMBER: Rgb = Rgb(0xF5, 0xB8, 0x18);

    // Палитра 3D-стенда и чёрной FX37s
    const STAND_RING: Rgb = Rgb(0x2A, 0x2E, 0x38);
    const CAR_DARK: Rgb = Rgb(0x18, 0x1A, 0x20);
    const CAR_BODY: Rgb = Rgb(0x52, 0x58, 0x66);
    const CAR_CHROME: Rgb = Rgb(0xC8, 0xD0, 0xDC);
    const CAR_RIM: Rgb = Rgb(0xB8, 0xC0, 0xCC);
    const CAR_XENON: Rgb = Rgb(0xD8, 0xF0, 0xFF);
    const CAR_TAIL: Rgb = Rgb(0xF0, 0x20, 0x28);

    const PRESETS: [u32; 4] = [1_000, 5_000, 10_000, 50_000];
    const PRESET_LABELS: [&str; 4] = ["1к", "5к", "10к", "50к"];

    // Таблица синуса на четверть круга (0..64 -> 0..1024)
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

    /// Проекция 3D-точки (x: длина, y: высота, z: ширина) на экран с поворотом вокруг Y.
    #[inline]
    fn proj(x: i32, y: i32, z: i32, s: i32, c: i32, cx: i32, base_y: i32) -> (i32, i32, i32) {
        let rx = (x * c - z * s) >> 10;
        let rz = (x * s + z * c) >> 10;
        let sx = cx + rx;
        let sy = base_y - y + ((rz * 270) >> 10);
        (sx, sy, rz)
    }

    fn draw_wheel(s: &mut Dot, sx: i32, sy: i32) {
        disc(s, sx, sy, 11, CAR_DARK, BLACK);
        ring(s, sx, sy, 5, 8, CAR_RIM, CAR_DARK);
        disc(s, sx, sy, 2, CAR_CHROME, CAR_DARK);
    }

    /// Вращающаяся 3D Infiniti FX37s на подиуме.
    fn draw_turntable_fx37s(s: &mut Dot, cx: i32, base_y: i32, angle: u8, accent: Rgb) {
        let sa = sin_fp(angle);
        let ca = cos_fp(angle);

        // 1. Крутящийся подиум (эллипс из 16 сегментов + 4 метки вращения)
        let r_stand = 76;
        let mut prev = proj(r_stand, 0, 0, sa, ca, cx, base_y);
        for i in 1..=16u8 {
            let a = i.wrapping_mul(16);
            let px = (r_stand * cos_fp(a)) >> 10;
            let pz = (r_stand * sin_fp(a)) >> 10;
            let cur = proj(px, 0, pz, sa, ca, cx, base_y);
            let col = if i % 4 == 0 { accent } else { STAND_RING };
            line(s, prev.0, prev.1, cur.0, cur.1, 2, col, BLACK);
            prev = cur;
        }

        // Координаты 4 колёс
        let wheels_3d = [
            (-40, 11, -26),
            (-40, 11, 26),
            (40, 11, -26),
            (40, 11, 26),
        ];
        let mut wheels = [(0, 0, 0); 4];
        for (i, &(wx, wy, wz)) in wheels_3d.iter().enumerate() {
            wheels[i] = proj(wx, wy, wz, sa, ca, cx, base_y);
        }

        // Дальние колёса (рисуем до кузова)
        for &(sx, sy, rz) in &wheels {
            if rz < 0 {
                draw_wheel(s, sx, sy);
            }
        }

        // 2. Каркас кузова FX37s (левая и правая стороны)
        // [0] задний низ, [1] задний фонарь, [2] задняя крыша, [3] передняя крыша,
        // [4] основание лобового, [5] край капота/фара, [6] передний бампер низ
        const PROF: [(i32, i32, i32); 7] = [
            (-64, 11, 25),
            (-62, 26, 26),
            (-32, 42, 20),
            (8, 43, 20),
            (30, 28, 26),
            (64, 24, 24),
            (66, 11, 23),
        ];

        let mut left = [(0, 0, 0); 7];
        let mut right = [(0, 0, 0); 7];
        for i in 0..7 {
            let (x, y, w) = PROF[i];
            left[i] = proj(x, y, -w, sa, ca, cx, base_y);
            right[i] = proj(x, y, w, sa, ca, cx, base_y);
        }

        // Поперечные линии (бамперы, капот, лобовое, крыша, багажник)
        for i in 0..7 {
            let col = if i == 2 || i == 3 { CAR_CHROME } else { CAR_BODY };
            line(s, left[i].0, left[i].1, right[i].0, right[i].1, 2, col, BLACK);
        }

        // Боковые контуры (левый и правый борт)
        for side in [&left, &right] {
            // Нижний порог
            line(s, side[0].0, side[0].1, side[6].0, side[6].1, 2, CAR_BODY, BLACK);
            // Подоконная линия (от заднего фонаря до передней фары)
            line(s, side[1].0, side[1].1, side[4].0, side[4].1, 2, CAR_CHROME, BLACK);
            line(s, side[4].0, side[4].1, side[5].0, side[5].1, 2, CAR_BODY, BLACK);
            // Задняя часть и передняя часть
            line(s, side[0].0, side[0].1, side[1].0, side[1].1, 2, CAR_BODY, BLACK);
            line(s, side[5].0, side[5].1, side[6].0, side[6].1, 2, CAR_BODY, BLACK);
            // Купеобразная крыша (хром)
            line(s, side[1].0, side[1].1, side[2].0, side[2].1, 2, CAR_CHROME, BLACK);
            line(s, side[2].0, side[2].1, side[3].0, side[3].1, 2, CAR_CHROME, BLACK);
            line(s, side[3].0, side[3].1, side[4].0, side[4].1, 2, CAR_CHROME, BLACK);
        }

        // 3. Ксеноновые фары спереди и красные фонари сзади
        let fl_in = proj(63, 23, -14, sa, ca, cx, base_y);
        let fr_in = proj(63, 23, 14, sa, ca, cx, base_y);
        line(s, left[5].0, left[5].1, fl_in.0, fl_in.1, 3, CAR_XENON, BLACK);
        line(s, right[5].0, right[5].1, fr_in.0, fr_in.1, 3, CAR_XENON, BLACK);

        let rl_in = proj(-61, 25, -14, sa, ca, cx, base_y);
        let rr_in = proj(-61, 25, 14, sa, ca, cx, base_y);
        line(s, left[1].0, left[1].1, rl_in.0, rl_in.1, 3, CAR_TAIL, BLACK);
        line(s, right[1].0, right[1].1, rr_in.0, rr_in.1, 3, CAR_TAIL, BLACK);

        // Ближние колёса (поверх кузова)
        for &(sx, sy, rz) in &wheels {
            if rz >= 0 {
                draw_wheel(s, sx, sy);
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
            Self { saved, goal, delta: 5_000, angle: 28, screen: Screen::Main }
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

        /// Быстрая перерисовка только области со стендом (без кольца прогресса).
        fn draw_car_frame(&self, api: &'static Api) {
            let mut s = Dot(api);
            Surface::rect(&mut s, C - 96, 82, 192, 92, 0);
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

            // Кнопки - и +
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
