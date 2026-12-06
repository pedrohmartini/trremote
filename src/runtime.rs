//! Ponte entre o tokio (rede) e o loop principal do GTK (interface).

use std::future::Future;
use std::sync::OnceLock;

use tokio::runtime::Runtime;

fn runtime() -> &'static Runtime {
    static RT: OnceLock<Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("runtime tokio")
    })
}

/// Roda `fut` no tokio e chama `done` com o resultado na thread do GTK.
pub fn spawn<T: Send + 'static>(
    fut: impl Future<Output = T> + Send + 'static,
    done: impl FnOnce(T) + 'static,
) {
    let handle = runtime().spawn(fut);
    gtk::glib::spawn_future_local(async move {
        if let Ok(v) = handle.await {
            done(v);
        }
    });
}
