use thiserror::Error;

/// Errors of the eptr2 client.
#[derive(Debug, Error)]
pub enum Error {
    /// The call key is not one of the schema's endpoints or aliases.
    #[error("unknown call key '{key}'{hint}")]
    UnknownCall { key: String, hint: String },

    /// A parameter the call does not accept. eptr2 refuses it rather than sending a wider query.
    #[error("call '{key}' does not accept parameter '{param}'; accepted: {accepted:?}")]
    UnknownParam {
        key: String,
        param: String,
        accepted: Vec<String>,
    },

    /// A required parameter without a default was not given.
    #[error("call '{key}' needs parameter '{param}'")]
    MissingParam { key: String, param: String },

    /// A parameter value of the wrong type or format.
    #[error("parameter '{param}': {reason}")]
    InvalidParam { param: String, reason: String },

    /// EPİAŞ no longer serves this request: the call is gone, or it ignores a given parameter and
    /// returns the whole market's data. Not sent unless
    /// [`ClientBuilder::allow_discontinued`](crate::ClientBuilder::allow_discontinued) is set.
    #[error("{notice}")]
    Discontinued { key: String, notice: String },

    /// Credentials were not given and not found in the environment.
    #[error(
        "credentials missing: set EPTR_USERNAME and EPTR_PASSWORD or pass them to ClientBuilder"
    )]
    MissingCredentials,

    /// The login service refused the credentials, failed, or answered without a ticket. Its answer
    /// is left out on purpose: EPİAŞ's test login has repeated the password in an error.
    #[error(
        "login failed with status {status} (the answer is not shown: it can contain the password)"
    )]
    Login { status: u16 },

    /// The Transparency Platform answered with an error status.
    #[error("request failed with status {status}: {body}")]
    Http { status: u16, body: String },

    /// A network or transport error.
    #[error(transparent)]
    Transport(#[from] ureq::Error),

    /// The response was not JSON.
    #[error("response is not JSON: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
