use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eframe::egui;
use egui::{Color32, RichText};

use myshared_core::room::{self, ClientCmd, ClientEvent};
use myshared_core::wire::Member;
use myshared_core::{
    fetch, net, Progress, RecvOptions, SendOptions, Sender, Ticket, TransferEvent,
};

const BG: Color32 = Color32::from_rgb(14, 15, 20);
const PANEL: Color32 = Color32::from_rgb(22, 24, 33);
const INPUT: Color32 = Color32::from_rgb(30, 33, 45);
const ACCENT: Color32 = Color32::from_rgb(124, 92, 255);
const CYAN: Color32 = Color32::from_rgb(34, 211, 238);
const MUTED: Color32 = Color32::from_rgb(140, 145, 165);

const AVATARS: [Color32; 6] = [
    Color32::from_rgb(124, 92, 255),
    Color32::from_rgb(34, 211, 238),
    Color32::from_rgb(251, 146, 60),
    Color32::from_rgb(74, 222, 128),
    Color32::from_rgb(244, 114, 182),
    Color32::from_rgb(250, 204, 21),
];

#[derive(PartialEq, Eq, Clone, Copy)]
enum Screen {
    Home,
    Create,
    Room,
}

enum Job {
    Host(PathBuf),
    Join(String),
    Download {
        ticket: String,
        token: u32,
        out: PathBuf,
    },
}

enum Ev {
    HostReady(Arc<Sender>),
    Joined(tokio::sync::mpsc::UnboundedSender<ClientCmd>),
    State(myshared_core::wire::RoomState),
    Chat(myshared_core::wire::Chat),
    Closed,
    Error(String),
    Progress(u64, u64, u64),
    Downloaded(String),
}

#[derive(Default)]
struct Shared {
    evs: std::sync::Mutex<Vec<Ev>>,
    ctx: std::sync::Mutex<Option<egui::Context>>,
}

impl Shared {
    fn push(&self, ev: Ev) {
        self.evs.lock().unwrap().push(ev);
        if let Some(c) = self.ctx.lock().unwrap().as_ref() {
            c.request_repaint();
        }
    }
    fn drain(&self) -> Vec<Ev> {
        std::mem::take(&mut *self.evs.lock().unwrap())
    }
}

struct App {
    shared: Arc<Shared>,
    jobs: mpsc::Sender<Job>,
    ctx_sent: bool,

    screen: Screen,
    create_path: String,
    ticket_input: String,

    host: Option<Arc<Sender>>,
    guest_cmd: Option<tokio::sync::mpsc::UnboundedSender<ClientCmd>>,

    ticket: String,
    members: Vec<Member>,
    my_slot: u32,
    can_download: bool,
    files: Vec<String>,
    total_bytes: u64,

    chat: Vec<myshared_core::wire::Chat>,
    seen: usize,
    draft: String,
    renaming: Option<(u32, String)>,

    out_dir: String,
    downloading: bool,
    progress: Option<(u64, u64, u64)>,
    downloaded: Option<String>,

    status: String,
    error: Option<String>,
}

impl App {
    fn new() -> Self {
        let shared = Arc::new(Shared::default());
        let jobs = spawn_worker(shared.clone());
        let home = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".into());
        Self {
            shared,
            jobs,
            ctx_sent: false,
            screen: Screen::Home,
            create_path: String::new(),
            ticket_input: String::new(),
            host: None,
            guest_cmd: None,
            ticket: String::new(),
            members: Vec::new(),
            my_slot: 0,
            can_download: true,
            files: Vec::new(),
            total_bytes: 0,
            chat: Vec::new(),
            seen: 0,
            draft: String::new(),
            renaming: None,
            out_dir: home,
            downloading: false,
            progress: None,
            downloaded: None,
            status: String::new(),
            error: None,
        }
    }

    fn draw(&mut self, ui: &mut egui::Ui) {
        if !self.ctx_sent {
            *self.shared.ctx.lock().unwrap() = Some(ui.ctx().clone());
            style(ui.ctx());
            self.ctx_sent = true;
        }
        self.pump();

        match self.screen {
            Screen::Home => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(BG))
                    .show(ui, |ui| self.home(ui));
            }
            Screen::Create => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(BG))
                    .show(ui, |ui| self.create(ui));
            }
            Screen::Room => self.room(ui),
        }

        if self.downloading || self.host.is_some() || self.guest_cmd.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }
    }

    // ---------------------------------------------------------------- home

    fn home(&mut self, ui: &mut egui::Ui) {
        ui.add_space(36.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("myshared")
                    .size(40.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("Comparte archivos entre personas. Sin servidores, cifrado de extremo a extremo.")
                    .size(15.0)
                    .color(MUTED),
            );
        });
        ui.add_space(40.0);

        let avail = ui.available_width();
        let card = (avail - 60.0) / 2.0;

        ui.horizontal_top(|ui| {
            // --- create
            ui.allocate_ui_with_layout(
                egui::vec2(card, 260.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                egui::Frame::group(ui.style())
                    .inner_margin(egui::Margin::same(18))
                    .show(ui, |ui| {
                        ui.set_min_height(220.0);
                        ui.set_max_width(card - 40.0);
                        ui.label(RichText::new("Crear una sala").size(20.0).strong());
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Elige una carpeta y comparte el código que se genera.")
                                .color(MUTED),
                        );
                        ui.add_space(16.0);
                        if big_button(ui, "Crear sala", ACCENT).clicked() {
                            self.screen = Screen::Create;
                            self.error = None;
                        }
                    });
            },
            );

            ui.add_space(20.0);

            // --- join
            ui.allocate_ui_with_layout(
                egui::vec2(card, 260.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                egui::Frame::group(ui.style())
                    .inner_margin(egui::Margin::same(18))
                    .show(ui, |ui| {
                        ui.set_min_height(220.0);
                        ui.set_max_width(card - 40.0);
                        ui.label(RichText::new("Unirme a una sala").size(20.0).strong());
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Pega el código que te han pasado por WhatsApp, email o en persona.")
                                .color(MUTED),
                        );
                        ui.add_space(10.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut self.ticket_input)
                                .hint_text("myshared:v1:…")
                                .desired_rows(2)
                                .desired_width(f32::INFINITY)
                                .font(egui::TextStyle::Monospace),
                        );
                        ui.add_space(8.0);
                        if big_button(ui, "Entrar", CYAN).clicked() {
                            self.start_join();
                        }
                    });
            },
            );
        });

        ui.add_space(16.0);
        if let Some(e) = &self.error {
            ui.colored_label(Color32::from_rgb(240, 100, 100), e);
        }

        ui.add_space(10.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("Todo va cifrado entre los dos ordenadores. El código caduca cuando el anfitrión cierra la sala.")
                    .size(12.0)
                    .color(MUTED),
            );
        });
    }

    fn create(&mut self, ui: &mut egui::Ui) {
        ui.add_space(24.0);
        ui.horizontal(|ui| {
            if ui.button("←  Atrás").clicked() {
                self.screen = Screen::Home;
            }
        });
        ui.add_space(10.0);
        ui.label(RichText::new("¿Qué quieres compartir?").size(24.0).strong());
        ui.add_space(4.0);
        ui.label(
            RichText::new("Una carpeta completa o un archivo suelto. Arrástralo aquí mismo.")
                .color(MUTED),
        );
        ui.add_space(18.0);

        // drag & drop
        let dropped = ui.ctx().input(|i| i.raw.dropped_files.clone());
        if let Some(f) = dropped.first() {
            self.create_path = f.path().display().to_string();
        }

        let area = egui::vec2(ui.available_width(), 90.0);
        let (rect, resp) = ui.allocate_exact_size(area, egui::Sense::click());
        let hovering = resp.hovered();
        ui.painter().rect(
            rect,
            egui::CornerRadius::same(10),
            if hovering { INPUT } else { PANEL },
            egui::Stroke::new(1.0, if hovering { ACCENT } else { INPUT }),
            egui::StrokeKind::Inside,
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(14.0)), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(14.0);
                ui.label(
                    RichText::new("Arrastra una carpeta o un archivo")
                        .size(16.0)
                        .color(if hovering { Color32::WHITE } else { MUTED }),
                );
            });
        });

        ui.add_space(14.0);
        ui.label("…o escribe la ruta:");
        ui.add(
            egui::TextEdit::singleline(&mut self.create_path)
                .hint_text("/home/tu-usuario/Descargas/mi-carpeta")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(16.0);
        if big_button(ui, "Crear la sala", ACCENT).clicked() && !self.create_path.trim().is_empty()
        {
            self.error = None;
            self.status = "Indexando los archivos…".into();
            let _ = self
                .jobs
                .send(Job::Host(PathBuf::from(self.create_path.trim())));
        }
        if let Some(e) = &self.error {
            ui.add_space(8.0);
            ui.colored_label(Color32::from_rgb(240, 100, 100), e);
        }
    }

    // ---------------------------------------------------------------- room

    fn room(&mut self, ui: &mut egui::Ui) {
        // host polls its own state
        if let Some(h) = &self.host {
            self.members = h.members();
            let log = h.chat_log();
            if log.len() != self.seen {
                self.chat = log;
                self.seen = self.chat.len();
            }
            self.ticket = h.ticket_string();
        }

        egui::Panel::top("room_top")
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("←").clicked() {
                        self.leave();
                    }
                    ui.label(RichText::new("Sala").size(18.0).strong());
                    ui.add_space(8.0);
                    if !self.ticket.is_empty() && ui.button("Copiar código").clicked() {
                        ui.ctx().copy_text(self.ticket.clone());
                        self.status = "Código copiado".into();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(
                                RichText::new("Salir de la sala")
                                    .color(Color32::from_rgb(240, 120, 120)),
                            )
                            .clicked()
                        {
                            self.leave();
                        }
                    });
                });
            });

        egui::Panel::left("people")
            .resizable(false)
            .exact_size(250.0)
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(14, 12)),
            )
            .show(ui, |ui| {
                ui.label(RichText::new(format!("Personas · {}", self.members.len())).strong());
                ui.add_space(8.0);
                if self.members.is_empty() {
                    ui.label(RichText::new("Nadie todavía.").color(MUTED));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Comparte el código de arriba para que entren.")
                            .size(12.0)
                            .color(MUTED),
                    );
                }
                let is_host = self.host.is_some();
                for m in self.members.clone() {
                    let editing = self.renaming.as_ref().map(|(s, _)| *s) == Some(m.slot);
                    if editing {
                        let mut done: Option<String> = None;
                        if let Some((_, buf)) = self.renaming.as_mut() {
                            ui.horizontal(|ui| {
                                if ui.text_edit_singleline(buf).lost_focus() {
                                    done = Some(buf.clone());
                                }
                            });
                        }
                        if let Some(name) = done {
                            if let Some(h) = &self.host {
                                h.rename_member(m.slot, name);
                            }
                            self.renaming = None;
                        }
                        continue;
                    }
                    ui.horizontal(|ui| {
                        avatar(ui, m.slot, &m.name);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&m.name).strong());
                            if is_host {
                                let mut allowed = m.allowed;
                                if ui
                                    .checkbox(
                                        &mut allowed,
                                        RichText::new("puede descargar").size(12.0),
                                    )
                                    .changed()
                                {
                                    if let Some(h) = &self.host {
                                        h.set_allowed(m.slot, allowed);
                                    }
                                }
                            } else {
                                ui.label(
                                    RichText::new(if m.allowed {
                                        "puede descargar"
                                    } else {
                                        "solo chat"
                                    })
                                    .size(12.0)
                                    .color(MUTED),
                                );
                            }
                        });
                        if is_host && ui.small_button("renombrar").clicked() {
                            self.renaming = Some((m.slot, m.name.clone()));
                        }
                    });
                    ui.add_space(2.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    if let Some(h) = &self.host {
                        if ui.button("Nuevo código (expulsa a todos)").clicked() {
                            if let Ok(t) = h.rotate() {
                                self.ticket = t;
                                self.chat.clear();
                                self.seen = 0;
                                self.status = "Código nuevo generado".into();
                            }
                        }
                    }
                });
            });

        egui::Panel::bottom("room_bottom")
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ui, |ui| {
                if let Some((done, total, bps)) = self.progress {
                    let frac = if total > 0 {
                        done as f32 / total as f32
                    } else {
                        0.0
                    };
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .show_percentage()
                            .desired_width(f32::INFINITY),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} / {}  ·  {}/s",
                            human(done),
                            human(total),
                            human(bps)
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                } else if let Some(msg) = &self.downloaded {
                    ui.label(RichText::new(msg).color(Color32::from_rgb(90, 200, 120)));
                } else if let Some(e) = &self.error {
                    ui.colored_label(Color32::from_rgb(240, 100, 100), e);
                } else {
                    ui.label(
                        RichText::new(if self.status.is_empty() {
                            format!(
                                "{} archivos · {}",
                                self.files.len(),
                                human(self.total_bytes)
                            )
                        } else {
                            self.status.clone()
                        })
                        .size(12.0)
                        .color(MUTED),
                    );
                }
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(BG)
                    .inner_margin(egui::Margin::same(14)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Chat").size(16.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.host.is_none() {
                            let label = if self.can_download {
                                "Descargar archivos"
                            } else {
                                "Sin permiso todavía"
                            };
                            if ui
                                .add_enabled(
                                    self.can_download && !self.downloading,
                                    egui::Button::new(label),
                                )
                                .clicked()
                            {
                                self.start_download();
                            }
                        }
                    });
                });
                ui.separator();

                let h = ui.available_height() - 44.0;
                egui::ScrollArea::vertical()
                    .max_height(h)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if self.chat.is_empty() {
                            ui.add_space(20.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("Aún no hay mensajes. Di hola 👋").color(MUTED),
                                );
                            });
                        }
                        for c in &self.chat {
                            bubble(ui, c.slot, &c.name, &c.text);
                        }
                    });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.draft)
                            .hint_text("Escribe un mensaje…")
                            .desired_width(ui.available_width() - 90.0),
                    );
                    let send = ui
                        .add_enabled(!self.draft.trim().is_empty(), egui::Button::new("Enviar"))
                        .clicked()
                        || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    if send {
                        let text = self.draft.trim().to_string();
                        if !text.is_empty() {
                            if let Some(h) = &self.host {
                                h.say("Tú", text);
                            } else if let Some(cmd) = &self.guest_cmd {
                                let _ = cmd.send(ClientCmd::Chat(text));
                            }
                            self.draft.clear();
                        }
                    }
                });
            });
    }

    // ---------------------------------------------------------------- actions

    fn start_join(&mut self) {
        self.error = None;
        let t = self.ticket_input.trim().to_string();
        if t.is_empty() {
            self.error = Some("Pega un código primero.".into());
            return;
        }
        self.status = "Conectando con la sala…".into();
        let _ = self.jobs.send(Job::Join(t));
    }

    fn start_download(&mut self) {
        self.error = None;
        self.downloaded = None;
        self.downloading = true;
        self.progress = None;
        let _ = self.jobs.send(Job::Download {
            ticket: self.ticket.clone(),
            token: self.my_slot,
            out: PathBuf::from(self.out_dir.clone()),
        });
    }

    fn leave(&mut self) {
        self.screen = Screen::Home;
        self.host = None;
        self.guest_cmd = None;
        self.members.clear();
        self.chat.clear();
        self.seen = 0;
        self.ticket.clear();
        self.progress = None;
        self.downloaded = None;
        self.downloading = false;
        self.status.clear();
    }

    fn pump(&mut self) {
        for ev in self.shared.drain() {
            match ev {
                Ev::HostReady(h) => {
                    self.ticket = h.ticket_string();
                    self.host = Some(h);
                    self.screen = Screen::Room;
                    self.status = "Sala creada. Comparte el código.".into();
                }
                Ev::Joined(cmd) => {
                    self.guest_cmd = Some(cmd);
                    self.screen = Screen::Room;
                    self.status = "Dentro. Ya puedes chatear.".into();
                }
                Ev::State(st) => {
                    self.my_slot = st.you;
                    self.can_download = st
                        .members
                        .iter()
                        .find(|m| m.slot == st.you)
                        .map(|m| m.allowed)
                        .unwrap_or(false);
                    self.members = st.members;
                    self.files = st.files;
                    self.total_bytes = st.total_bytes;
                    self.ticket = self.ticket_input.trim().to_string();
                }
                Ev::Chat(c) => self.chat.push(c),
                Ev::Closed => {
                    self.guest_cmd = None;
                    self.error = Some("La sala se ha cerrado.".into());
                    if self.screen == Screen::Room && self.host.is_none() {
                        self.screen = Screen::Home;
                    }
                }
                Ev::Error(e) => {
                    self.error = Some(e);
                    self.screen = if self.host.is_some() {
                        Screen::Room
                    } else {
                        Screen::Home
                    };
                }
                Ev::Progress(d, t, b) => {
                    self.progress = Some((d, t, b));
                    self.downloading = true;
                }
                Ev::Downloaded(p) => {
                    self.downloading = false;
                    self.progress = None;
                    self.downloaded = Some(format!("✔ Descargado en {p}"));
                }
            }
        }
        if self.screen == Screen::Room && self.host.is_none() && self.guest_cmd.is_none() {
            // still connecting
        }
    }
}

// -------------------------------------------------------------------- widgets

fn big_button(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).size(16.0).color(Color32::WHITE))
        .fill(color)
        .min_size(egui::vec2(ui.available_width(), 46.0));
    ui.add(btn)
}

fn avatar(ui: &mut egui::Ui, slot: u32, name: &str) {
    let color = AVATARS[(slot as usize) % AVATARS.len()];
    let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 16.0, color);
    let initial = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initial,
        egui::FontId::proportional(15.0),
        Color32::WHITE,
    );
}

fn bubble(ui: &mut egui::Ui, slot: u32, name: &str, text: &str) {
    let color = AVATARS[(slot as usize) % AVATARS.len()];
    ui.horizontal_top(|ui| {
        avatar(ui, slot, name);
        ui.vertical(|ui| {
            ui.label(RichText::new(name).size(12.0).color(color));
            egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.label(text);
                });
        });
    });
    ui.add_space(2.0);
}

fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = INPUT;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.5);
    v.widgets.inactive.weak_bg_fill = INPUT;
    v.widgets.hovered.weak_bg_fill = PANEL;
    v.widgets.active.weak_bg_fill = ACCENT;
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 8.0);
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.5));
        s.text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(14.5));
        s.text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::proportional(24.0));
    });
}

// -------------------------------------------------------------------- worker

fn spawn_worker(shared: Arc<Shared>) -> mpsc::Sender<Job> {
    let (tx, rx) = mpsc::channel::<Job>();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio");
        while let Ok(job) = rx.recv() {
            match job {
                Job::Host(p) => {
                    let sh = shared.clone();
                    rt.spawn(async move { do_host(p, sh).await });
                }
                Job::Join(t) => {
                    let sh = shared.clone();
                    rt.spawn(async move { do_join(t, sh).await });
                }
                Job::Download { ticket, token, out } => {
                    let sh = shared.clone();
                    rt.spawn(async move { do_download(ticket, token, out, sh).await });
                }
            }
        }
    });
    tx
}

async fn do_host(path: PathBuf, sh: Arc<Shared>) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let state_dir = std::env::temp_dir().join(format!("myshared-room-{nanos:x}"));
    let opts = SendOptions {
        chunk_size: 1024 * 1024,
        bind: None,
        state_dir,
        room: true,
    };
    match Sender::start(&path, opts, Progress::silent()).await {
        Ok(sender) => {
            let sender = Arc::new(sender);
            sh.push(Ev::HostReady(sender.clone()));
            if let Err(e) = sender.run().await {
                sh.push(Ev::Error(format!("{e:#}")));
            }
        }
        Err(e) => sh.push(Ev::Error(format!("{e:#}"))),
    }
}

async fn do_join(ticket: String, sh: Arc<Shared>) {
    let t = match Ticket::decode(&ticket) {
        Ok(t) => t,
        Err(e) => {
            sh.push(Ev::Error(format!("Código inválido: {e:#}")));
            return;
        }
    };
    let ep = match net::bind_default().await {
        Ok(e) => e,
        Err(e) => {
            sh.push(Ev::Error(format!("{e:#}")));
            return;
        }
    };
    let client = match room::join(&ep, t.ep.clone(), t.sid, None).await {
        Ok(c) => c,
        Err(e) => {
            sh.push(Ev::Error(format!("No se pudo entrar: {e:#}")));
            return;
        }
    };
    sh.push(Ev::Joined(client.cmd.clone()));
    let mut rx = client.events;
    while let Some(ev) = rx.recv().await {
        match ev {
            ClientEvent::State(s) => sh.push(Ev::State(s)),
            ClientEvent::Chat(c) => sh.push(Ev::Chat(c)),
            ClientEvent::Closed => {
                sh.push(Ev::Closed);
                break;
            }
        }
    }
    let _ = &ep;
}

async fn do_download(ticket: String, token: u32, out: PathBuf, sh: Arc<Shared>) {
    let t = match Ticket::decode(&ticket) {
        Ok(t) => t,
        Err(e) => {
            sh.push(Ev::Error(format!("Código inválido: {e:#}")));
            return;
        }
    };
    let (progress, mut rx) = Progress::channel();
    {
        let sh2 = sh.clone();
        tokio::spawn(async move {
            while let Ok(ev) = rx.recv().await {
                if let TransferEvent::Progress {
                    done_bytes,
                    total_bytes,
                    bps,
                    ..
                } = ev
                {
                    sh2.push(Ev::Progress(done_bytes, total_bytes, bps));
                }
            }
        });
    }
    let opts = RecvOptions {
        out,
        window: 8,
        local: false,
        resume: true,
        verify: false,
        stop_after: None,
        room_token: token,
    };
    match fetch(&t, opts, progress).await {
        Ok(st) => sh.push(Ev::Downloaded(st.out.display().to_string())),
        Err(e) => sh.push(Ev::Error(format!("{e:#}"))),
    }
}

fn human(n: u64) -> String {
    const U: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < 5 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", U[i])
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 680.0])
            .with_min_inner_size([760.0, 520.0])
            .with_title("myshared"),
        ..Default::default()
    };
    let mut app = App::new();
    eframe::run_ui_native("myshared", options, move |ui, _frame| app.draw(ui))
}
