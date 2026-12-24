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

    const W: u16 = 0xFFFF;
    const SOFT: u16 = rgb565(0xC8, 0xC8, 0xC8);
    const GREY: u16 = rgb565(0x8A, 0x8A, 0x8A);
    const CARD: Rgb = Rgb(0x22, 0x22, 0x26);
    const TRACK: Rgb = Rgb(0x1E, 0x1E, 0x24);
    const RED: Rgb = Rgb(0xD7, 0x19, 0x21);
    const BLUE: Rgb = Rgb(0x3B, 0x9E, 0xFF);
    const GREEN: Rgb = Rgb(0x25, 0xD3, 0x66);
    const AMBER: Rgb = Rgb(0xF5, 0xB8, 0x18);

    // Палитра чёрной FX37s (графитовый металлик + хром, чтобы читалась на чёрном AMOLED)
    const CAR_BODY: Rgb = Rgb(0x1E, 0x20, 0x26);
    const CAR_DARK: Rgb = Rgb(0x12, 0x14, 0x18);
    const CAR_GLASS: Rgb = Rgb(0x0A, 0x0C, 0x10);
    const CAR_CHROME: Rgb = Rgb(0x9A, 0xA2, 0xB0);
    const CAR_RIM: Rgb = Rgb(0xB8, 0xC0, 0xCC);
    const CAR_XENON: Rgb = Rgb(0xD8, 0xEC, 0xFF);
    const CAR_TAIL: Rgb = Rgb(0xE8, 0x22, 0x2A);

    const PRESETS: [u32; 4] = [1_000, 5_000, 10_000, 50_000];
    const PRESET_LABELS: [&str; 4] = ["1к", "5к", "10к", "50к"];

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

    /// Профиль чёрной Infiniti FX37s (смотрит вправо), центр по X = cx, нижняя кромка колёс = base_y.
    fn draw_fx37s(s: &mut Dot, cx: i32, base_y: i32) {
        let x0 = cx - 86;
        let y0 = base_y - 54;

        // Тень / линия дороги под машиной
        Surface::rect(s, x0 + 8, base_y, 156, 2, rgb565(0x28, 0x2C, 0x34));

        // Нижняя часть кузова (длинный капот справа, мощная корма слева)
        rrect(s, x0, y0 + 22, 172, 24, 9, CAR_BODY, BLACK);
        // Скруглённый капот и передний бампер
        rrect(s, x0 + 114, y0 + 20, 58, 22, 8, CAR_BODY, BLACK);
        // Купеобразная крыша (силуэт FX37s)
        rrect(s, x0 + 22, y0 + 4, 88, 24, 12, CAR_BODY, BLACK);
        // Задняя стойка
        line(s, x0 + 26, y0 + 8, x0 + 8, y0 + 24, 7, CAR_BODY, BLACK);
        // Лобовое стекло (наклон)
        line(s, x0 + 104, y0 + 7, x0 + 124, y0 + 22, 7, CAR_BODY, BLACK);

        // Остекление (тонировка)
        rrect(s, x0 + 30, y0 + 8, 76, 14, 6, CAR_GLASS, CAR_BODY);
        // Средняя стойка между окнами
        Surface::rect(s, x0 + 68, y0 + 8, 4, 14, CAR_BODY.rgb565());

        // Хромированная окантовка крыши и подоконная линия (чтобы чёрный кузов чётко выделялся)
        line(s, x0 + 24, y0 + 6, x0 + 104, y0 + 5, 2, CAR_CHROME, BLACK);
        line(s, x0 + 104, y0 + 5, x0 + 125, y0 + 20, 2, CAR_CHROME, BLACK);
        line(s, x0 + 24, y0 + 6, x0 + 6, y0 + 22, 2, CAR_CHROME, BLACK);
        Surface::rect(s, x0 + 24, y0 + 22, 98, 2, CAR_CHROME.rgb565());
        // Блик на капоте
        line(s, x0 + 124, y0 + 21, x0 + 166, y0 + 24, 2, Rgb(0x52, 0x58, 0x66), CAR_BODY);

        // Фирменная «жабра» FX37s на переднем крыле
        rrect(s, x0 + 104, y0 + 28, 10, 6, 2, CAR_DARK, CAR_BODY);
        Surface::rect(s, x0 + 105, y0 + 30, 8, 1, CAR_CHROME.rgb565());

        // Передняя ксеноновая фара (справа) и задний красный фонарь (слева)
        rrect(s, x0 + 158, y0 + 25, 13, 6, 3, CAR_XENON, CAR_BODY);
        rrect(s, x0 + 2, y0 + 24, 12, 6, 3, CAR_TAIL, CAR_BODY);

        // Колёсные арки и 21" диски
        for wx in [x0 + 34, x0 + 136] {
            let wy = base_y - 14;
            // Вырез арки
            disc(s, wx, wy, 18, BLACK, CAR_BODY);
            // Резина
            disc(s, wx, wy, 15, CAR_DARK, BLACK);
            // Серебристый диск
            ring(s, wx, wy, 7, 11, CAR_RIM, CAR_DARK);
            // Центральный колпачок и спицы
            disc(s, wx, wy, 4, CAR_CHROME, CAR_DARK);
            Surface::rect(s, wx - 9, wy - 1, 18, 2, CAR_RIM.rgb565());
            Surface::rect(s, wx - 1, wy - 9, 2, 18, CAR_RIM.rgb565());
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
            Self { saved, goal, delta: 5_000, screen: Screen::Main }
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

        fn draw_main(&self, s: &mut Dot) {
            let saved_h = self.saved / 100;
            let goal_h = (self.goal / 100).max(1);
            let sweep = (saved_h.min(goal_h) * 65536) / goal_h;
            let accent = self.accent();

            arc(s, C, C, 204, 220, 49152, sweep, accent, Some(TRACK), BLACK);
            centre(s, C, 58, "FX37S", accent.rgb565());

            // Чёрная Infiniti FX37s (вид сбоку)
            draw_fx37s(s, C, 150);

            let mut big_b = Buf::<16>::new();
            big_b.push_k(self.saved, "k");
            let big_s = big_b.as_str();
            let scale = if big_s.len() > 6 { 4 } else { 5 };
            let bw = big_width(big_s, scale);
            big(s, C - bw / 2, 174, big_s, scale, W);

            let pct10 = (saved_h * 1000 + goal_h / 2) / goal_h;
            let mut sub = Buf::<40>::new();
            sub.push_u32(pct10 / 10);
            sub.push_str(".");
            sub.push_u32(pct10 % 10);
            sub.push_str("%  из ");
            sub.push_k(self.goal, "к");
            centre(s, C, 228, sub.as_str(), SOFT);

            let mut rem = Buf::<40>::new();
            if self.saved >= self.goal {
                rem.push_str("Цель достигнута!");
            } else {
                rem.push_str("Осталось ");
                rem.push_k(self.goal - self.saved, "к");
            }
            centre(s, C, 256, rem.as_str(), GREY);

            // Кнопки - и +
            let (lx, rx, by) = (C - 64, C + 64, 336);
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
        st.draw(api);

        loop {
            let wait = motor.wait().unwrap_or(u32::MAX);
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
                            let (lx, rx, by) = (C - 64, C + 64, 336);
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
