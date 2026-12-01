//! Errors as Chromium gives them: its net error number (`-105`) and message, never a translation.

use std::fmt;

/// A request that failed, or that the binding or the library refused before it started.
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

    /// Something the binding refuses before the library sees it (a NUL in the URL or the method).
    pub fn invalid(message: impl Into<String>) -> Error {
        Error::new(ERR_INVALID_ARGUMENT, message)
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

    /// TLS failures, as Chromium 159 numbers them: the handshake (`SSL_*`, the client certificate's, ECH's, ALPN's,
    /// TLS 1.3's downgrade and early-data version, the proxy's certificate) and the server's certificate (`-2xx`).
    pub fn is_tls(&self) -> bool {
        (-299..=-200).contains(&self.net)
            || matches!(
                self.net,
                -107 | -110 | -113 | -114 | -117 | -122 | -123 | -125 | -126 | -134 | -135 | -136 | -141 | -150 | -151 | -153 | -156 | -159 | -164 | -167 | -172 | -177 | -179 | -180 | -181 | -183 | -184
            )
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

/// Chromium's names of its net errors, without the "net::" prefix: every one `net/base/net_error_list.h` defines at
/// Chromium 159, the library's version (`tests/abi.rs` checks the table against the library's `lfnet_error_name`).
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
        -14 => "ERR_UPLOAD_FILE_CHANGED",
        -15 => "ERR_SOCKET_NOT_CONNECTED",
        -16 => "ERR_FILE_EXISTS",
        -17 => "ERR_FILE_PATH_TOO_LONG",
        -18 => "ERR_FILE_NO_SPACE",
        -19 => "ERR_FILE_VIRUS_INFECTED",
        -20 => "ERR_BLOCKED_BY_CLIENT",
        -21 => "ERR_NETWORK_CHANGED",
        -22 => "ERR_BLOCKED_BY_ADMINISTRATOR",
        -23 => "ERR_SOCKET_IS_CONNECTED",
        -25 => "ERR_UPLOAD_STREAM_REWIND_NOT_SUPPORTED",
        -26 => "ERR_CONTEXT_SHUT_DOWN",
        -27 => "ERR_BLOCKED_BY_RESPONSE",
        -29 => "ERR_CLEARTEXT_NOT_PERMITTED",
        -30 => "ERR_BLOCKED_BY_CSP",
        -32 => "ERR_BLOCKED_BY_ORB",
        -33 => "ERR_NETWORK_ACCESS_REVOKED",
        -34 => "ERR_BLOCKED_BY_FINGERPRINTING_PROTECTION",
        -35 => "ERR_BLOCKED_IN_INCOGNITO_BY_ADMINISTRATOR",
        -36 => "ERR_LOCAL_NETWORK_PERMISSION_MISSING",
        -37 => "ERR_STRICT_ECH_REQUIRED",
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
        -124 => "ERR_WINSOCK_UNEXPECTED_WRITTEN_BYTES",
        -125 => "ERR_SSL_DECOMPRESSION_FAILURE_ALERT",
        -126 => "ERR_SSL_BAD_RECORD_MAC_ALERT",
        -127 => "ERR_PROXY_AUTH_REQUESTED",
        -130 => "ERR_PROXY_CONNECTION_FAILED",
        -131 => "ERR_MANDATORY_PROXY_CONFIGURATION_FAILED",
        -133 => "ERR_PRECONNECT_MAX_SOCKET_LIMIT",
        -134 => "ERR_SSL_CLIENT_AUTH_PRIVATE_KEY_ACCESS_DENIED",
        -135 => "ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY",
        -136 => "ERR_PROXY_CERTIFICATE_INVALID",
        -137 => "ERR_NAME_RESOLUTION_FAILED",
        -138 => "ERR_NETWORK_ACCESS_DENIED",
        -139 => "ERR_TEMPORARILY_THROTTLED",
        -141 => "ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED",
        -142 => "ERR_MSG_TOO_BIG",
        -145 => "ERR_WS_PROTOCOL_ERROR",
        -147 => "ERR_ADDRESS_IN_USE",
        -150 => "ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN",
        -151 => "ERR_CLIENT_AUTH_CERT_TYPE_UNSUPPORTED",
        -153 => "ERR_SSL_DECRYPT_ERROR_ALERT",
        -154 => "ERR_WS_THROTTLE_QUEUE_TOO_LARGE",
        -156 => "ERR_SSL_SERVER_CERT_CHANGED",
        -159 => "ERR_SSL_UNRECOGNIZED_NAME_ALERT",
        -160 => "ERR_SOCKET_SET_RECEIVE_BUFFER_SIZE_ERROR",
        -161 => "ERR_SOCKET_SET_SEND_BUFFER_SIZE_ERROR",
        -162 => "ERR_SOCKET_RECEIVE_BUFFER_SIZE_UNCHANGEABLE",
        -163 => "ERR_SOCKET_SEND_BUFFER_SIZE_UNCHANGEABLE",
        -164 => "ERR_SSL_CLIENT_AUTH_CERT_BAD_FORMAT",
        -166 => "ERR_ICANN_NAME_COLLISION",
        -167 => "ERR_SSL_SERVER_CERT_BAD_FORMAT",
        -168 => "ERR_CT_STH_PARSING_FAILED",
        -169 => "ERR_CT_STH_INCOMPLETE",
        -170 => "ERR_UNABLE_TO_REUSE_CONNECTION_FOR_PROXY_AUTH",
        -171 => "ERR_CT_CONSISTENCY_PROOF_PARSING_FAILED",
        -172 => "ERR_SSL_OBSOLETE_CIPHER",
        -173 => "ERR_WS_UPGRADE",
        -174 => "ERR_READ_IF_READY_NOT_IMPLEMENTED",
        -176 => "ERR_NO_BUFFER_SPACE",
        -177 => "ERR_SSL_CLIENT_AUTH_NO_COMMON_ALGORITHMS",
        -178 => "ERR_EARLY_DATA_REJECTED",
        -179 => "ERR_WRONG_VERSION_ON_EARLY_DATA",
        -180 => "ERR_TLS13_DOWNGRADE_DETECTED",
        -181 => "ERR_SSL_KEY_USAGE_INCOMPATIBLE",
        -182 => "ERR_INVALID_ECH_CONFIG_LIST",
        -183 => "ERR_ECH_NOT_NEGOTIATED",
        -184 => "ERR_ECH_FALLBACK_CERTIFICATE_INVALID",
        -186 => "ERR_PROXY_UNABLE_TO_CONNECT_TO_DESTINATION",
        -187 => "ERR_PROXY_DELEGATE_CANCELED_CONNECT_REQUEST",
        -188 => "ERR_PROXY_DELEGATE_CANCELED_CONNECT_RESPONSE",
        -189 => "ERR_CONTROL_MSG_TOO_BIG",
        -190 => "ERR_MULTICAST_NOT_ALLOWED",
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
        -219 => "ERR_CERT_SELF_SIGNED_LOCAL_NETWORK",
        -220 => "ERR_CERT_END",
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
        -327 => "ERR_PAC_SCRIPT_FAILED",
        -328 => "ERR_REQUEST_RANGE_NOT_SATISFIABLE",
        -329 => "ERR_MALFORMED_IDENTITY",
        -330 => "ERR_CONTENT_DECODING_FAILED",
        -331 => "ERR_NETWORK_IO_SUSPENDED",
        -336 => "ERR_NO_SUPPORTED_PROXIES",
        -337 => "ERR_HTTP2_PROTOCOL_ERROR",
        -338 => "ERR_INVALID_AUTH_CREDENTIALS",
        -339 => "ERR_UNSUPPORTED_AUTH_SCHEME",
        -340 => "ERR_ENCODING_DETECTION_FAILED",
        -341 => "ERR_MISSING_AUTH_CREDENTIALS",
        -342 => "ERR_UNEXPECTED_SECURITY_LIBRARY_STATUS",
        -343 => "ERR_MISCONFIGURED_AUTH_ENVIRONMENT",
        -344 => "ERR_UNDOCUMENTED_SECURITY_LIBRARY_STATUS",
        -345 => "ERR_RESPONSE_BODY_TOO_BIG_TO_DRAIN",
        -346 => "ERR_RESPONSE_HEADERS_MULTIPLE_CONTENT_LENGTH",
        -347 => "ERR_INCOMPLETE_HTTP2_HEADERS",
        -348 => "ERR_PAC_NOT_IN_DHCP",
        -349 => "ERR_RESPONSE_HEADERS_MULTIPLE_CONTENT_DISPOSITION",
        -350 => "ERR_RESPONSE_HEADERS_MULTIPLE_LOCATION",
        -351 => "ERR_HTTP2_SERVER_REFUSED_STREAM",
        -352 => "ERR_HTTP2_PING_FAILED",
        -354 => "ERR_CONTENT_LENGTH_MISMATCH",
        -355 => "ERR_INCOMPLETE_CHUNKED_ENCODING",
        -356 => "ERR_QUIC_PROTOCOL_ERROR",
        -357 => "ERR_RESPONSE_HEADERS_TRUNCATED",
        -358 => "ERR_QUIC_HANDSHAKE_FAILED",
        -360 => "ERR_HTTP2_INADEQUATE_TRANSPORT_SECURITY",
        -361 => "ERR_HTTP2_FLOW_CONTROL_ERROR",
        -362 => "ERR_HTTP2_FRAME_SIZE_ERROR",
        -363 => "ERR_HTTP2_COMPRESSION_ERROR",
        -364 => "ERR_PROXY_AUTH_REQUESTED_WITH_NO_CONNECTION",
        -365 => "ERR_HTTP_1_1_REQUIRED",
        -366 => "ERR_PROXY_HTTP_1_1_REQUIRED",
        -367 => "ERR_PAC_SCRIPT_TERMINATED",
        -370 => "ERR_INVALID_HTTP_RESPONSE",
        -371 => "ERR_CONTENT_DECODING_INIT_FAILED",
        -372 => "ERR_HTTP2_RST_STREAM_NO_ERROR_RECEIVED",
        -375 => "ERR_TOO_MANY_RETRIES",
        -376 => "ERR_HTTP2_STREAM_CLOSED",
        -379 => "ERR_HTTP_RESPONSE_CODE_FAILURE",
        -380 => "ERR_QUIC_CERT_ROOT_NOT_KNOWN",
        -381 => "ERR_QUIC_GOAWAY_REQUEST_CAN_BE_RETRIED",
        -382 => "ERR_TOO_MANY_ACCEPT_CH_RESTARTS",
        -383 => "ERR_INCONSISTENT_IP_ADDRESS_SPACE",
        -384 => "ERR_CACHED_IP_ADDRESS_SPACE_BLOCKED_BY_LOCAL_NETWORK_ACCESS_POLICY",
        -385 => "ERR_BLOCKED_BY_LOCAL_NETWORK_ACCESS_CHECKS",
        -386 => "ERR_ZSTD_WINDOW_SIZE_TOO_BIG",
        -387 => "ERR_DICTIONARY_LOAD_FAILED",
        -388 => "ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER",
        -400 => "ERR_CACHE_MISS",
        -401 => "ERR_CACHE_READ_FAILURE",
        -402 => "ERR_CACHE_WRITE_FAILURE",
        -403 => "ERR_CACHE_OPERATION_NOT_SUPPORTED",
        -404 => "ERR_CACHE_OPEN_FAILURE",
        -405 => "ERR_CACHE_CREATE_FAILURE",
        -406 => "ERR_CACHE_RACE",
        -407 => "ERR_CACHE_CHECKSUM_READ_FAILURE",
        -408 => "ERR_CACHE_CHECKSUM_MISMATCH",
        -409 => "ERR_CACHE_LOCK_TIMEOUT",
        -410 => "ERR_CACHE_AUTH_FAILURE_AFTER_READ",
        -411 => "ERR_CACHE_ENTRY_NOT_SUITABLE",
        -412 => "ERR_CACHE_DOOM_FAILURE",
        -413 => "ERR_CACHE_OPEN_OR_CREATE_FAILURE",
        -414 => "ERR_CACHE_COMPRESSION_FAILURE",
        -501 => "ERR_INSECURE_RESPONSE",
        -502 => "ERR_NO_PRIVATE_KEY_FOR_CERT",
        -503 => "ERR_ADD_USER_CERT_FAILED",
        -504 => "ERR_INVALID_SIGNED_EXCHANGE",
        -505 => "ERR_INVALID_WEB_BUNDLE",
        -506 => "ERR_TRUST_TOKEN_OPERATION_FAILED",
        -507 => "ERR_TRUST_TOKEN_OPERATION_SUCCESS_WITHOUT_SENDING_REQUEST",
        -508 => "ERR_HTTPENGINE_PROVIDER_IN_USE",
        -701 => "ERR_PKCS12_IMPORT_BAD_PASSWORD",
        -702 => "ERR_PKCS12_IMPORT_FAILED",
        -703 => "ERR_IMPORT_CA_CERT_NOT_CA",
        -704 => "ERR_IMPORT_CERT_ALREADY_EXISTS",
        -705 => "ERR_IMPORT_CA_CERT_FAILED",
        -706 => "ERR_IMPORT_SERVER_CERT_FAILED",
        -707 => "ERR_PKCS12_IMPORT_INVALID_MAC",
        -708 => "ERR_PKCS12_IMPORT_INVALID_FILE",
        -709 => "ERR_PKCS12_IMPORT_UNSUPPORTED",
        -710 => "ERR_KEY_GENERATION_FAILED",
        -712 => "ERR_PRIVATE_KEY_EXPORT_FAILED",
        -713 => "ERR_SELF_SIGNED_CERT_GENERATION_FAILED",
        -714 => "ERR_CERT_DATABASE_CHANGED",
        -716 => "ERR_CERT_VERIFIER_CHANGED",
        -800 => "ERR_DNS_MALFORMED_RESPONSE",
        -801 => "ERR_DNS_SERVER_REQUIRES_TCP",
        -803 => "ERR_DNS_TIMED_OUT",
        -804 => "ERR_DNS_CACHE_MISS",
        -805 => "ERR_DNS_SEARCH_EMPTY",
        -806 => "ERR_DNS_SORT_ERROR",
        -808 => "ERR_DNS_SECURE_RESOLVER_HOSTNAME_RESOLUTION_FAILED",
        -809 => "ERR_DNS_NAME_HTTPS_ONLY",
        -810 => "ERR_DNS_REQUEST_CANCELLED",
        -811 => "ERR_DNS_NO_MATCHING_SUPPORTED_ALPN",
        -814 => "ERR_DNS_SECURE_PROBE_RECORD_INVALID",
        -815 => "ERR_DNS_CACHE_INVALIDATION_IN_PROGRESS",
        -816 => "ERR_DNS_FORMAT_ERROR",
        -817 => "ERR_DNS_SERVER_FAILURE",
        -818 => "ERR_DNS_NOT_IMPLEMENTED",
        -819 => "ERR_DNS_REFUSED",
        -820 => "ERR_DNS_OTHER_FAILURE",
        -821 => "ERR_DNS_DIRECT_ONLY",
        -900 => "ERR_BLOB_INVALID_CONSTRUCTION_ARGUMENTS",
        -901 => "ERR_BLOB_OUT_OF_MEMORY",
        -902 => "ERR_BLOB_FILE_WRITE_FAILED",
        -903 => "ERR_BLOB_SOURCE_DIED_IN_TRANSIT",
        -904 => "ERR_BLOB_DEREFERENCED_WHILE_BUILDING",
        -905 => "ERR_BLOB_REFERENCED_BLOB_BROKEN",
        -906 => "ERR_BLOB_REFERENCED_FILE_UNAVAILABLE",
        _ => return None,
    })
}
