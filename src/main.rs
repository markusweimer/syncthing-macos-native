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

    iced::daemon("Syncthing", app::update, app::view)
        .subscription(app::subscription)
        .theme(app::theme)
        .run_with(app::init)
}
