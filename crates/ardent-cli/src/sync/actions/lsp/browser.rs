//! Start each verified format's configured server while the project browser is open.
use std::sync::atomic::Ordering;
use std::thread::{self, JoinHandle};

use ardent_format::FormatPlugin;

use super::{Project, Server};

pub(crate) struct BrowserServers {
    project: Project,
    workers: Vec<JoinHandle<()>>,
}

impl BrowserServers {
    pub(crate) fn new(project: Project) -> Self {
        Self {
            project,
            workers: Vec::new(),
        }
    }

    pub(crate) fn update(&mut self, formats: &[FormatPlugin]) {
        self.project.language_servers.retain(|name, connection| {
            formats.iter().any(|format| {
                format.name == name
                    && format.language_server.is_some()
                    && format.revision_hash == connection.package_revision
            })
        });
        for format in formats
            .iter()
            .filter(|format| format.language_server.is_some())
        {
            let Ok(server) = Server::configured(&self.project, format) else {
                continue;
            };
            let Ok(connection) = server.connection() else {
                continue;
            };
            if connection.warmup_started.swap(true, Ordering::AcqRel) {
                continue;
            }
            let worker_connection = connection.clone();
            let worker = thread::Builder::new()
                .name(format!("ardent-lsp-{}", format.name))
                .spawn(move || {
                    let active = || !worker_connection.retired.load(Ordering::Acquire);
                    let Ok(mut documents) = worker_connection.lock(&active) else {
                        return;
                    };
                    if documents.is_none() {
                        match server.start(None, &active, worker_connection.retired.clone()) {
                            Ok(session) => *documents = Some(session),
                            Err(error) => {
                                let _ = worker_connection.warmup_error.set(error.to_string());
                            }
                        }
                    }
                });
            match worker {
                Ok(worker) => self.workers.push(worker),
                Err(error) => {
                    let _ = connection.warmup_error.set(error.to_string());
                }
            }
        }
    }

    pub(crate) fn poll(&mut self) -> bool {
        let mut finished = false;
        for worker in self.workers.extract_if(.., |worker| worker.is_finished()) {
            let _ = worker.join();
            finished = true;
        }
        finished
    }
}

impl Drop for BrowserServers {
    fn drop(&mut self) {
        self.project.language_servers.retain(|_, _| false);
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}
