//! Client du socket de kidwardend : une connexion, des requêtes l'une après l'autre.

use kidwarden_core::i18n::Text;
use kidwarden_core::protocol::{MAX_LINE, PROTOCOL_VERSION, Request, Response};
use kidwarden_core::texts;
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

texts! {
    fn unreachable(error: &str) {
        fr: "démon kidwardend injoignable : {error}",
        en: "cannot reach the kidwardend daemon: {error}",
        es: "no se puede acceder al demonio kidwardend: {error}",
        it: "impossibile raggiungere il demone kidwardend: {error}",
    }
    fn interrupted(error: &str) {
        fr: "connexion au démon interrompue : {error}",
        en: "connection to the daemon interrupted: {error}",
        es: "conexión con el demonio interrumpida: {error}",
        it: "connessione al demone interrotta: {error}",
    }
    fn timeout() {
        fr: "le démon ne répond pas",
        en: "the daemon does not answer",
        es: "el demonio no responde",
        it: "il demone non risponde",
    }
    fn garbled(error: &str) {
        fr: "réponse du démon incompréhensible : {error}",
        en: "incomprehensible answer from the daemon: {error}",
        es: "respuesta incomprensible del demonio: {error}",
        it: "risposta incomprensibile del demone: {error}",
    }
    fn other_protocol(daemon: u32, client: u32) {
        fr: "protocole {daemon}, ce client parle le protocole {client}",
        en: "protocol {daemon}, this client speaks protocol {client}",
        es: "protocolo {daemon}, este cliente habla el protocolo {client}",
        it: "protocollo {daemon}, questo client parla il protocollo {client}",
    }
    fn too_long() {
        fr: "réponse trop longue",
        en: "answer too long",
        es: "respuesta demasiado larga",
        it: "risposta troppo lunga",
    }
}

impl Error {
    pub fn text(&self) -> Text {
        match self {
            Self::Connect(e) => unreachable(&e.to_string()),
            Self::Io(e) => interrupted(&e.to_string()),
            Self::Timeout => timeout(),
            Self::Protocol(m) => garbled(m),
        }
    }
}

/// Dans la langue du processus.
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.text().fmt(f)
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
            Response::Hello { protocol, .. } => Err(Error::Protocol(
                other_protocol(*protocol, PROTOCOL_VERSION).to_string(),
            )),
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
            return Err(Error::Protocol(too_long().to_string()));
        }
        serde_json::from_str(&self.line).map_err(|e| Error::Protocol(e.to_string()))
    }
}
