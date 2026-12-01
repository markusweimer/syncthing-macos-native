mod api;
mod app;
mod daemon;
mod instance;
mod tray;
mod ui;

fn main() -> iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("syncthing_native=debug".parse().unwrap()),
        )
        .init();

    iced::application("Syncthing", app::update, app::view)
        .subscription(app::subscription)
        .theme(app::theme)
        .window(iced::window::Settings {
            size: iced::Size::new(480.0, 600.0),
            min_size: Some(iced::Size::new(360.0, 400.0)),
            ..Default::default()
        })
        .run_with(app::init)
}
