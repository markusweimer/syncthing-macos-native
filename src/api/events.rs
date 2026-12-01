use crate::api::client::ApiClient;
use crate::app::Message;
use std::sync::Arc;

pub fn subscription(client: Arc<ApiClient>) -> iced::Subscription<Message> {
    iced::Subscription::run_with_id(
        "syncthing-events",
        futures::stream::unfold((client, 0u64), |(client, since)| async move {
            match client.get_events(since, 30).await {
                Ok(events) => {
                    let last_id = events.last().map(|e| e.id).unwrap_or(since);
                    Some((Message::SyncthingEvents(events), (client, last_id.max(since))))
                }
                Err(_) => {
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    Some((Message::ConnectionLost, (client, since)))
                }
            }
        }),
    )
}
