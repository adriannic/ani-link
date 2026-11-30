use std::{
    mem,
    process::{Command, Stdio},
    sync::mpsc::channel,
    thread,
};

use crate::{
    app,
    config::Config,
    download::DownloadToken,
    page::{AppUpdate, Page},
    presets::{square_box, transparent_button_cond},
    scraper::anime::Anime,
    search_page::SearchPage,
};
use dirs::state_dir;
use iced::{
    Element, Event, Length, Padding, Subscription, Task,
    alignment::Horizontal,
    event::{self, Status},
    keyboard::{
        Event::KeyPressed,
        Key,
        key::Named::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Enter, Escape},
    },
    never,
    time::{self, Duration},
    widget::{
        Column, Id, Scrollable, column, container,
        operation::snap_to,
        rich_text,
        scrollable::{self, Direction, Scrollbar},
        span,
    },
};
use itertools::Itertools;
use libmpv2::Mpv;
use notify_rust::Notification;
use reqwest::Client;
use rust_i18n::t;

const EPISODES_SCROLLABLE_ID: &str = "episodes_scrollable";
pub const WHITELIST: [&str; 3] = ["mp4upload", "ok.ru", "my.mail.ru"];

#[derive(Clone, Debug)]
pub enum Action {
    Play,
    Stream,
}

#[derive(Debug, Clone)]
pub enum Message {
    Click(usize),
    KeyPressed(Key),
    Retrieved(Action, Vec<String>),
}

pub struct EpisodesPage {
    pub config: Config,
    pub client: Client,
    pub search_query: String,
    pub search_selected: usize,
    pub selected: usize,
    pub anime_list: Vec<Anime>,
    pub anime: Anime,
    pub episodes: Vec<f64>,
}

impl Page for EpisodesPage {
    fn view(&self) -> iced::Element<'_, crate::app::Message> {
        let selected = self.selected;
        column![
            square_box(
                column![
                    container(
                        Scrollable::new(Column::with_children(
                            self.episodes.iter().enumerate().map(|(i, episode)| {
                                Element::new(
                                    transparent_button_cond(&format!("{episode}"), || {
                                        selected == i
                                    })
                                    .on_press(app::Message::Episodes(Message::Click(i))),
                                )
                            })
                        ))
                        .id(Id::new(EPISODES_SCROLLABLE_ID))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .direction(Direction::Vertical(Scrollbar::new()))
                    )
                    .padding(Padding {
                        top: 6.0,
                        right: 6.0,
                        bottom: 3.0,
                        left: 6.0
                    }),
                    container(
                        rich_text![
                            span(format!("{}:", t!("up")))
                                .color(self.config.theme().palette().text),
                            span(" ↑ K ").color(self.config.theme().palette().primary),
                            span(format!(" {}:", t!("down")))
                                .color(self.config.theme().palette().text),
                            span(" ↓ J ").color(self.config.theme().palette().primary),
                            span(format!(" {}:", t!("confirm")))
                                .color(self.config.theme().palette().text),
                            span(" → L Enter ").color(self.config.theme().palette().primary),
                            span(format!(" {}:", t!("download")))
                                .color(self.config.theme().palette().text),
                            span(" D ").color(self.config.theme().palette().primary),
                            span(" Syncplay:").color(self.config.theme().palette().text),
                            span(" S ").color(self.config.theme().palette().primary),
                            span(format!(" {}:", t!("exit")))
                                .color(self.config.theme().palette().text),
                            span(" ← H Esc Q").color(self.config.theme().palette().primary),
                        ]
                        .on_link_click(never)
                    )
                    .align_x(Horizontal::Center)
                    .width(Length::Fill),
                ]
                .spacing(3)
                .padding(3)
            )
            .width(Length::Fill),
        ]
        .into()
    }

    #[allow(clippy::too_many_lines)]
    fn update(&mut self, message: crate::app::Message) -> AppUpdate {
        if let app::Message::Episodes(message) = message {
            match message {
                Message::Retrieved(action, mirrors) => {
                    match action {
                        Action::Play => self.play_episode(mirrors),
                        Action::Stream => stream_episode(mirrors),
                    }
                    AppUpdate::None
                }
                Message::Click(index) => {
                    if self.selected != index {
                        self.selected = index;
                        return AppUpdate::None;
                    }

                    let anime = self.anime.clone();
                    let scraper = self.config.scraper;
                    let client = self.client.clone();
                    let episode = self.episodes.get(self.selected).unwrap_or(&0f64).to_owned();

                    AppUpdate::Task(Task::perform(
                        async move {
                            let mirrors =
                                scraper.try_get_mirrors(&client, &anime.slug, episode).await;

                            (Action::Play, mirrors)
                        },
                        |(action, mirrors)| {
                            app::Message::Episodes(Message::Retrieved(action, mirrors))
                        },
                    ))
                }
                Message::KeyPressed(key) => match key.as_ref() {
                    Key::Character("j") | Key::Named(ArrowDown) => {
                        self.selected = self
                            .selected
                            .saturating_add(1)
                            .clamp(0, self.episodes.len());
                        AppUpdate::Task(self.scroll_to_index())
                    }
                    Key::Character("k") | Key::Named(ArrowUp) => {
                        self.selected = self.selected.saturating_sub(1);
                        AppUpdate::Task(self.scroll_to_index())
                    }
                    Key::Character("l") | Key::Named(ArrowRight | Enter) => {
                        let anime = self.anime.clone();
                        let scraper = self.config.scraper;
                        let client = self.client.clone();
                        let episode = self.episodes.get(self.selected).unwrap_or(&0f64).to_owned();

                        AppUpdate::Task(Task::perform(
                            async move {
                                let mirrors =
                                    scraper.try_get_mirrors(&client, &anime.slug, episode).await;

                                (Action::Play, mirrors)
                            },
                            |(action, mirrors)| {
                                app::Message::Episodes(Message::Retrieved(action, mirrors))
                            },
                        ))
                    }
                    Key::Character("d") => {
                        let name = self.anime.title.clone();
                        let slug = self.anime.slug.clone();
                        let episode = self.episodes.get(self.selected).unwrap_or(&0f64).to_owned();

                        let _ = Notification::new()
                            .summary("Ani-link")
                            .body(&t!("downloading-episode", episode = episode, name = name))
                            .show()
                            .is_ok();

                        AppUpdate::Task(Task::perform(
                            async move {
                                DownloadToken {
                                    name,
                                    slug,
                                    episode,
                                }
                            },
                            |token| app::Message::Download(vec![token]),
                        ))
                    }
                    Key::Character("s") => {
                        let anime = self.anime.clone();
                        let scraper = self.config.scraper;
                        let client = self.client.clone();
                        let episode = self.episodes.get(self.selected).unwrap_or(&0f64).to_owned();

                        AppUpdate::Task(Task::perform(
                            async move {
                                let mirrors =
                                    scraper.try_get_mirrors(&client, &anime.slug, episode).await;

                                (Action::Stream, mirrors)
                            },
                            |(action, mirrors)| {
                                app::Message::Episodes(Message::Retrieved(action, mirrors))
                            },
                        ))
                    }
                    Key::Character("q" | "h") | Key::Named(ArrowLeft | Escape) => {
                        let mut page = SearchPage {
                            config: mem::take(&mut self.config),
                            client: mem::take(&mut self.client),
                            anime_list: self.anime_list.clone(),
                            query: mem::take(&mut self.search_query),
                            selected: self.search_selected,
                            filtered_list: mem::take(&mut self.anime_list),
                            image: None,
                        };

                        let image_task = page.fuzzy();

                        AppUpdate::Both((Box::new(page), image_task))
                    }
                    _ => AppUpdate::None,
                },
            }
        } else {
            AppUpdate::None
        }
    }

    fn subscription(&self) -> iced::Subscription<crate::app::Message> {
        Subscription::batch(vec![
            time::every(Duration::from_millis(100)).map(|_| app::Message::Update),
            event::listen_with(move |event, status, _| match (event, status) {
                (Event::Keyboard(KeyPressed { key, .. }), Status::Ignored) => {
                    Some(app::Message::Episodes(Message::KeyPressed(key)))
                }
                _ => None,
            }),
        ])
    }

    fn theme(&self) -> iced::Theme {
        self.config.theme()
    }
}

impl EpisodesPage {
    fn scroll_to_index(&self) -> Task<app::Message> {
        let list_len = self.episodes.len();

        if self.selected >= list_len {
            return Task::none();
        }

        #[allow(clippy::cast_precision_loss, clippy::as_conversions)]
        let offset = self.selected as f32 / list_len as f32;

        snap_to(
            Id::new(EPISODES_SCROLLABLE_ID),
            scrollable::RelativeOffset {
                x: 0.0,
                y: offset.clamp(0.0, 1.0),
            },
        )
    }

    fn play_episode(&self, mirrors: Vec<String>) {
        let viewable = mirrors
            .into_iter()
            .filter(|mirror| WHITELIST.iter().any(|elem| mirror.contains(elem)))
            .collect_vec();

        let success = viewable.into_iter().all(|mirror| {
            let _ = Notification::new()
                .summary("Ani-link")
                .body(&t!("open-mpv", mirror = mirror))
                .show()
                .is_ok();

            let (tx, rx) = channel();
            let mirror_clone = mirror;
            let save_on_quit = self.config.save_on_quit;

            thread::spawn(move || {
                let mut sent = false;
                let mirror = mirror_clone;
                #[allow(clippy::expect_used)]
                let mpv = Mpv::new().expect("Couldn't create mpv instance");

                #[allow(clippy::unwrap_used)]
                let watch_later = state_dir()
                    .map(|path| {
                        path.join("mpv/watch_later")
                            .as_path()
                            .to_str()
                            .unwrap()
                            .to_owned()
                    })
                    .unwrap();

                #[allow(clippy::unwrap_used)]
                mpv.set_property("osc", true).unwrap();
                #[allow(clippy::unwrap_used)]
                mpv.set_property("watch-later-directory", watch_later)
                    .unwrap();
                #[allow(clippy::unwrap_used)]
                mpv.set_property("input-default-bindings", true).unwrap();
                #[allow(clippy::unwrap_used)]
                mpv.set_property("force-window", true).unwrap();
                #[allow(clippy::unwrap_used)]
                mpv.set_property("keep-open", "no").unwrap();
                #[allow(clippy::unwrap_used)]
                mpv.set_property("resume-playback", "yes").unwrap();
                #[allow(clippy::unwrap_used)]
                mpv.set_property("idle", "no").unwrap();
                #[allow(clippy::unwrap_used)]
                mpv.set_property(
                    "save-position-on-quit",
                    if save_on_quit { "yes" } else { "no" },
                )
                .unwrap();
                #[allow(clippy::unwrap_used)]
                mpv.command("loadfile", &[&mirror, "replace"]).unwrap();
                loop {
                    if let Some(Ok(event)) = mpv.wait_event(-1.0) {
                        match event {
                            libmpv2::events::Event::EndFile(reason) => match reason {
                                0 | 3 => break,
                                4 if !sent => {
                                    let _ = tx.send(false).is_ok();
                                    break;
                                }
                                _ if !sent => {
                                    let _ = tx.send(true).is_ok();
                                    sent = true;
                                }
                                _ => {}
                            },
                            libmpv2::events::Event::PlaybackRestart if !sent => {
                                let _ = tx.send(true).is_ok();
                                sent = true;
                            }
                            libmpv2::events::Event::Shutdown if !sent => {
                                let _ = tx.send(false).is_ok();
                                break;
                            }
                            _ => {}
                        }
                    }
                }
                #[allow(clippy::unwrap_used)]
                mpv.command("quit", &[]).unwrap();
            });

            rx.recv().unwrap_or(false)
        });

        if !success {
            let _ = Notification::new()
                .summary("Ani-link")
                .body(&t!("error-mpv"))
                .show()
                .is_ok();
        }
    }
}

fn stream_episode(mirrors: Vec<String>) {
    let viewable = mirrors
        .into_iter()
        .filter(|mirror| WHITELIST.iter().any(|elem| mirror.contains(elem)))
        .collect_vec();

    let success = viewable.into_iter().any(|mirror| {
        let mut command = Command::new(format!(
            "syncplay{}",
            if cfg!(target_os = "windows") {
                ".exe"
            } else {
                ""
            }
        ));

        command
            .arg(mirror)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
    });

    if !success {
        let _ = Notification::new()
            .summary("Ani-link")
            .body(&t!("error-syncplay"))
            .show()
            .is_ok();
    }
}
