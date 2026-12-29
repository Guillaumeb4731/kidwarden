//! Client du socket de kidwardend : une connexion, des requêtes l'une après l'autre.

use kidwarden_core::protocol::{MAX_LINE, PROTOCOL_VERSION, Request, Response};
use std::fmt;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

/// Délai d'attente d'une réponse ordinaire.
const TIMEOUT: Duration = Duration::from_secs(60);
/// `Authenticate` attend que l'administrateur tape son mot de passe.
const AUTH_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug)]
pub enum Error {
    /// Le démon n'est pas joignable (arrêté, socket absent ou interdit).
    Connect(std::io::Error),
    Io(std::io::Error),
    Timeout,
    /// Réponse illisible ou version de protocole différente.
    Protocol(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Connect(e) => write!(f, "démon kidwardend injoignable : {e}"),
            Self::Io(e) => write!(f, "connexion au démon interrompue : {e}"),
            Self::Timeout => write!(f, "le démon ne répond pas"),
            Self::Protocol(m) => write!(f, "réponse du démon incompréhensible : {m}"),
        }
    }
}

impl std::error::Error for Error {}

pub struct Client {
    reader: BufReader<OwnedReadHalf>,
    writer: OwnedWriteHalf,
    line: String,
}

impl Client {
    /// Se connecte et vérifie la version du protocole. Rend aussi la réponse `Hello`.
    pub async fn connect(socket: impl AsRef<Path>) -> Result<(Self, Response), Error> {
        let stream = UnixStream::connect(socket).await.map_err(Error::Connect)?;
        let (r, w) = stream.into_split();
        let mut client = Self {
            reader: BufReader::new(r),
            writer: w,
            line: String::new(),
        };
        let hello = client.call(&Request::Hello).await?;
        match &hello {
            Response::Hello { protocol, .. } if *protocol == PROTOCOL_VERSION => {
                Ok((client, hello))
            }
            Response::Hello { protocol, .. } => Err(Error::Protocol(format!(
                "protocole {protocol}, ce client parle le protocole {PROTOCOL_VERSION}"
            ))),
            other => Err(Error::Protocol(format!("{other:?}"))),
        }
    }

    pub async fn call(&mut self, req: &Request) -> Result<Response, Error> {
        let limit = if matches!(req, Request::Authenticate) {
            AUTH_TIMEOUT
        } else {
            TIMEOUT
        };
        tokio::time::timeout(limit, self.exchange(req))
            .await
            .map_err(|_| Error::Timeout)?
    }

    async fn exchange(&mut self, req: &Request) -> Result<Response, Error> {
        let mut out = serde_json::to_vec(req).map_err(|e| Error::Protocol(e.to_string()))?;
        out.push(b'\n');
        self.writer.write_all(&out).await.map_err(Error::Io)?;
        self.line.clear();
        let n = (&mut self.reader)
            .take(MAX_LINE as u64 + 1)
            .read_line(&mut self.line)
            .await
            .map_err(Error::Io)?;
        if n == 0 {
            return Err(Error::Io(std::io::ErrorKind::UnexpectedEof.into()));
        }
        if n > MAX_LINE {
            return Err(Error::Protocol("réponse trop longue".into()));
        }
        serde_json::from_str(&self.line).map_err(|e| Error::Protocol(e.to_string()))
    }
}
