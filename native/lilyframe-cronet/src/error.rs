//! Errors as Chromium gives them: its net error number (`-105`) and message, never a translation.

use std::fmt;

/// A request that failed, or that the binding or Cronet refused before it started.
#[derive(Clone, Debug, PartialEq)]
pub struct Error {
    /// Chromium's net error (`net/base/net_error_list.h`): `-3` aborted, `-102` connection refused, `-105` name not
    /// resolved, `-2xx` certificate errors…
    pub net: i32,
    pub message: String,
}

impl Error {
    pub fn new(net: i32, message: impl Into<String>) -> Error {
        Error { net, message: message.into() }
    }

    /// The caller cancelled the request.
    pub fn aborted() -> Error {
        Error::new(ERR_ABORTED, "net::ERR_ABORTED")
    }

    /// Something the binding refuses before Cronet sees it (an empty header value, a NUL in the URL…).
    pub fn invalid(message: impl Into<String>) -> Error {
        Error::new(ERR_INVALID_ARGUMENT, message)
    }

    /// A `Cronet_RESULT` other than success, from a call that refused its arguments or its state.
    pub fn result(code: i32, what: &str) -> Error {
        let net = if (-199..=-100).contains(&code) { ERR_INVALID_ARGUMENT } else { ERR_FAILED };
        Error::new(net, format!("Cronet refused {what}: {}", result_name(code)))
    }

    /// `ERR_CONNECTION_REFUSED` for `-102`, `ERR_<number>` for a number not in the table.
    pub fn name(&self) -> String {
        match net_error_name(self.net) {
            Some(n) => n.to_string(),
            None => format!("ERR_{}", self.net),
        }
    }

    pub fn is_aborted(&self) -> bool {
        self.net == ERR_ABORTED
    }

    pub fn is_timeout(&self) -> bool {
        matches!(self.net, -7 | -118)
    }

    /// TLS failures: the handshake (`-1xx` SSL errors) and the certificate (`-2xx`).
    pub fn is_tls(&self) -> bool {
        (-299..=-200).contains(&self.net)
            || matches!(self.net, -107 | -110 | -112 | -113 | -117 | -123 | -125 | -126 | -129 | -134 | -137 | -141 | -148 | -151 | -153 | -159 | -164 | -167 | -172)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.name())
    }
}

impl std::error::Error for Error {}

pub const ERR_FAILED: i32 = -2;
pub const ERR_ABORTED: i32 = -3;
pub const ERR_INVALID_ARGUMENT: i32 = -4;

/// The names of the errors a page or an app commonly meets (`net/base/net_error_list.h`, Chromium 145).
pub fn net_error_name(net: i32) -> Option<&'static str> {
    Some(match net {
        -1 => "ERR_IO_PENDING",
        -2 => "ERR_FAILED",
        -3 => "ERR_ABORTED",
        -4 => "ERR_INVALID_ARGUMENT",
        -5 => "ERR_INVALID_HANDLE",
        -6 => "ERR_FILE_NOT_FOUND",
        -7 => "ERR_TIMED_OUT",
        -8 => "ERR_FILE_TOO_BIG",
        -9 => "ERR_UNEXPECTED",
        -10 => "ERR_ACCESS_DENIED",
        -11 => "ERR_NOT_IMPLEMENTED",
        -12 => "ERR_INSUFFICIENT_RESOURCES",
        -13 => "ERR_OUT_OF_MEMORY",
        -20 => "ERR_BLOCKED_BY_CLIENT",
        -21 => "ERR_NETWORK_CHANGED",
        -27 => "ERR_BLOCKED_BY_RESPONSE",
        -100 => "ERR_CONNECTION_CLOSED",
        -101 => "ERR_CONNECTION_RESET",
        -102 => "ERR_CONNECTION_REFUSED",
        -103 => "ERR_CONNECTION_ABORTED",
        -104 => "ERR_CONNECTION_FAILED",
        -105 => "ERR_NAME_NOT_RESOLVED",
        -106 => "ERR_INTERNET_DISCONNECTED",
        -107 => "ERR_SSL_PROTOCOL_ERROR",
        -108 => "ERR_ADDRESS_INVALID",
        -109 => "ERR_ADDRESS_UNREACHABLE",
        -110 => "ERR_SSL_CLIENT_AUTH_CERT_NEEDED",
        -111 => "ERR_TUNNEL_CONNECTION_FAILED",
        -112 => "ERR_NO_SSL_VERSIONS_ENABLED",
        -113 => "ERR_SSL_VERSION_OR_CIPHER_MISMATCH",
        -114 => "ERR_SSL_RENEGOTIATION_REQUESTED",
        -115 => "ERR_PROXY_AUTH_UNSUPPORTED",
        -117 => "ERR_BAD_SSL_CLIENT_AUTH_CERT",
        -118 => "ERR_CONNECTION_TIMED_OUT",
        -119 => "ERR_HOST_RESOLVER_QUEUE_TOO_LARGE",
        -120 => "ERR_SOCKS_CONNECTION_FAILED",
        -121 => "ERR_SOCKS_CONNECTION_HOST_UNREACHABLE",
        -122 => "ERR_ALPN_NEGOTIATION_FAILED",
        -123 => "ERR_SSL_NO_RENEGOTIATION",
        -125 => "ERR_SSL_DECOMPRESSION_FAILURE_ALERT",
        -126 => "ERR_SSL_BAD_RECORD_MAC_ALERT",
        -127 => "ERR_PROXY_AUTH_REQUESTED",
        -129 => "ERR_SSL_WEAK_SERVER_EPHEMERAL_DH_KEY",
        -130 => "ERR_PROXY_CONNECTION_FAILED",
        -131 => "ERR_MANDATORY_PROXY_CONFIGURATION_FAILED",
        -134 => "ERR_SSL_CLIENT_AUTH_PRIVATE_KEY_ACCESS_DENIED",
        -137 => "ERR_NAME_RESOLUTION_FAILED",
        -138 => "ERR_NETWORK_ACCESS_DENIED",
        -141 => "ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED",
        -148 => "ERR_SSL_UNRECOGNIZED_NAME_ALERT",
        -151 => "ERR_SSL_SERVER_CERT_CHANGED",
        -153 => "ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY",
        -159 => "ERR_SSL_CLIENT_AUTH_CERT_BAD_FORMAT",
        -164 => "ERR_SSL_OBSOLETE_CIPHER",
        -167 => "ERR_SSL_SERVER_CERT_BAD_FORMAT",
        -172 => "ERR_SSL_KEY_USAGE_INCOMPATIBLE",
        -200 => "ERR_CERT_COMMON_NAME_INVALID",
        -201 => "ERR_CERT_DATE_INVALID",
        -202 => "ERR_CERT_AUTHORITY_INVALID",
        -203 => "ERR_CERT_CONTAINS_ERRORS",
        -204 => "ERR_CERT_NO_REVOCATION_MECHANISM",
        -205 => "ERR_CERT_UNABLE_TO_CHECK_REVOCATION",
        -206 => "ERR_CERT_REVOKED",
        -207 => "ERR_CERT_INVALID",
        -208 => "ERR_CERT_WEAK_SIGNATURE_ALGORITHM",
        -210 => "ERR_CERT_NON_UNIQUE_NAME",
        -211 => "ERR_CERT_WEAK_KEY",
        -212 => "ERR_CERT_NAME_CONSTRAINT_VIOLATION",
        -213 => "ERR_CERT_VALIDITY_TOO_LONG",
        -214 => "ERR_CERTIFICATE_TRANSPARENCY_REQUIRED",
        -217 => "ERR_CERT_KNOWN_INTERCEPTION_BLOCKED",
        -300 => "ERR_INVALID_URL",
        -301 => "ERR_DISALLOWED_URL_SCHEME",
        -302 => "ERR_UNKNOWN_URL_SCHEME",
        -303 => "ERR_INVALID_REDIRECT",
        -310 => "ERR_TOO_MANY_REDIRECTS",
        -311 => "ERR_UNSAFE_REDIRECT",
        -312 => "ERR_UNSAFE_PORT",
        -320 => "ERR_INVALID_RESPONSE",
        -321 => "ERR_INVALID_CHUNKED_ENCODING",
        -322 => "ERR_METHOD_NOT_SUPPORTED",
        -323 => "ERR_UNEXPECTED_PROXY_AUTH",
        -324 => "ERR_EMPTY_RESPONSE",
        -325 => "ERR_RESPONSE_HEADERS_TOO_BIG",
        -330 => "ERR_CONTENT_DECODING_FAILED",
        -331 => "ERR_NETWORK_IO_SUSPENDED",
        -337 => "ERR_HTTP2_PROTOCOL_ERROR",
        -354 => "ERR_CONTENT_LENGTH_MISMATCH",
        -355 => "ERR_INCOMPLETE_CHUNKED_ENCODING",
        -356 => "ERR_QUIC_PROTOCOL_ERROR",
        -370 => "ERR_INVALID_HTTP_RESPONSE",
        -380 => "ERR_CONTENT_DECODING_INIT_FAILED",
        -400 => "ERR_CACHE_MISS",
        -501 => "ERR_INSECURE_RESPONSE",
        -800 => "ERR_DNS_MALFORMED_RESPONSE",
        -802 => "ERR_DNS_TIMED_OUT",
        _ => return None,
    })
}

/// `Cronet_RESULT`'s names (`cronet.idl_c.h`).
pub fn result_name(code: i32) -> String {
    let name = match code {
        0 => "SUCCESS",
        -100 => "ILLEGAL_ARGUMENT",
        -101 => "ILLEGAL_ARGUMENT_STORAGE_PATH_MUST_EXIST",
        -102 => "ILLEGAL_ARGUMENT_INVALID_PIN",
        -103 => "ILLEGAL_ARGUMENT_INVALID_HOSTNAME",
        -104 => "ILLEGAL_ARGUMENT_INVALID_HTTP_METHOD",
        -105 => "ILLEGAL_ARGUMENT_INVALID_HTTP_HEADER",
        -200 => "ILLEGAL_STATE",
        -201 => "ILLEGAL_STATE_STORAGE_PATH_IN_USE",
        -202 => "ILLEGAL_STATE_CANNOT_SHUTDOWN_ENGINE_FROM_NETWORK_THREAD",
        -203 => "ILLEGAL_STATE_ENGINE_ALREADY_STARTED",
        -204 => "ILLEGAL_STATE_REQUEST_ALREADY_STARTED",
        -205 => "ILLEGAL_STATE_REQUEST_NOT_INITIALIZED",
        -206 => "ILLEGAL_STATE_REQUEST_ALREADY_INITIALIZED",
        -207 => "ILLEGAL_STATE_REQUEST_NOT_STARTED",
        -208 => "ILLEGAL_STATE_UNEXPECTED_REDIRECT",
        -209 => "ILLEGAL_STATE_UNEXPECTED_READ",
        -210 => "ILLEGAL_STATE_READ_FAILED",
        -300 => "NULL_POINTER",
        -301 => "NULL_POINTER_HOSTNAME",
        -302 => "NULL_POINTER_SHA256_PINS",
        -303 => "NULL_POINTER_EXPIRATION_DATE",
        -304 => "NULL_POINTER_ENGINE",
        -305 => "NULL_POINTER_URL",
        -306 => "NULL_POINTER_CALLBACK",
        -307 => "NULL_POINTER_EXECUTOR",
        -308 => "NULL_POINTER_METHOD",
        -309 => "NULL_POINTER_HEADER_NAME",
        -310 => "NULL_POINTER_HEADER_VALUE",
        -311 => "NULL_POINTER_PARAMS",
        -312 => "NULL_POINTER_REQUEST_FINISHED_INFO_LISTENER_EXECUTOR",
        _ => return format!("Cronet_RESULT {code}"),
    };
    format!("Cronet_RESULT_{name}")
}
