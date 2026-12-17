// The HLC controllers have distinct event loops. Only their virtual plant is
// shared, and is never locked across a rendezvous. A worker owns the station
// policy, buffers and timer. No user input can reach its private queue.
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::thread::{self, JoinHandle};

enum Task {
    Event(u64, Rx),
    Frame(u64, Vec<u8>),
}
struct Status {
    label: String,
    deadline: Option<u64>,
    closed: bool,
    demands: u16,
    ended: Option<Ended>,
}
impl Server {
    fn status(&self) -> Status {
        Status {
            label: self.state(),
            deadline: self.deadline,
            closed: self.closed,
            demands: self.policy().demands,
            ended: self.policy().ended,
        }
    }
}
struct Update {
    status: Status,
    data: Vec<u8>,
    reads: usize,
}
struct Worker {
    sender: Option<SyncSender<Task>>,
    receiver: Receiver<Result<Update>>,
    process: Option<JoinHandle<()>>,
    status: Status,
}
impl Worker {
    fn new(config: Config, plant: Shared) -> Result<Self> {
        let (send, receive) = sync_channel(0);
        let (answer, updates) = sync_channel(0);
        let process = thread::Builder::new()
            .name("b1-secc-model".to_owned())
            .spawn(move || {
                let mut server = Server::new(config, plant);
                let init = Update {
                    status: server.status(),
                    data: Vec::new(),
                    reads: 0,
                };
                if answer.send(Ok(init)).is_err() {
                    return;
                }
                while let Ok(task) = receive.recv() {
                    let mut reads = 0;
                    let data = match task {
                        Task::Event(t, ev) => {
                            server.step(t, ev);
                            Ok(Vec::new())
                        }
                        Task::Frame(t, packet) => {
                            server.deliver(t, &packet, config.chunk, &mut reads)
                        }
                    };
                    let result = data.map(|data| Update {
                        status: server.status(),
                        data,
                        reads,
                    });
                    if answer.send(result).is_err() {
                        break;
                    }
                }
            })?;
        let status = updates.recv().context("SECC start")??.status;
        Ok(Self {
            sender: Some(send),
            receiver: updates,
            process: Some(process),
            status,
        })
    }
    fn event(&mut self, t: u64, ev: Rx) -> Result<()> {
        let (v, reads) = self.round(Task::Event(t, ev))?;
        ensure!(
            v.is_empty() && reads == 0,
            "control event produced application data"
        );
        Ok(())
    }
    fn round(&mut self, task: Task) -> Result<(Vec<u8>, usize)> {
        self.sender
            .as_ref()
            .context("station already joined")?
            .send(task)
            .map_err(|_| anyhow!("station task failed"))?;
        let update = self.receiver.recv().context("SECC worker stopped")??;
        self.status = update.status;
        Ok((update.data, update.reads))
    }
    fn exchange(&mut self, t: &mut Trace, packet: Vec<u8>) -> Result<Vec<u8>> {
        let (reply, reads) = self.round(Task::Frame(t.now, packet))?;
        ensure!(reads > 0 && !reply.is_empty(), "no SECC response");
        t.reads += reads;
        Ok(reply)
    }
    fn state(&self) -> String {
        self.status.label.clone()
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(worker) = self.process.take() {
            // Every round receives exactly one response, even on a model error.
            let _ = worker.join();
        }
    }
}
