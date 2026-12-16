use futures::{StreamExt, future, stream};

use super::{Event, Proxy};

pub(super) async fn watch(target: Proxy) -> zbus::Result<zbus::Task<()>> {
    let bus = zbus::Connection::session().await?;
    let watcher = zbus::Proxy::new(
        &bus,
        "org.kde.StatusNotifierWatcher",
        "/StatusNotifierWatcher",
        "org.kde.StatusNotifierWatcher",
    )
    .await?;
    let owners = watcher
        .receive_owner_changed()
        .await?
        .map(|owner| owner.is_some());
    let hosts = watcher.receive_all_signals().await?.filter_map(|signal| {
        future::ready(
            match signal.header().member().map(|member| member.as_str()) {
                Some("StatusNotifierHostRegistered") => Some(true),
                Some("StatusNotifierHostUnregistered") => Some(false),
                _ => None,
            },
        )
    });
    let mut changes = stream::select(owners, hosts);
    Ok(bus.executor().spawn(
        async move {
            while let Some(available) = changes.next().await {
                if target.unbounded_send(Event::StatusHost(available)).is_err() {
                    return;
                }
            }
            let _ = target.unbounded_send(Event::StatusHost(false));
        },
        "StatWisp status host",
    ))
}
