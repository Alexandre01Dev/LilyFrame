// lfnet.cc: lfnet.h over Chromium's //net (net::URLRequest), at Chrome stable 159.0.8154.34.
//
// DRAFT, NOT COMPILED YET. Written against the headers of tag 159.0.8154.34, read through Gitiles; it has not been
// through `gn gen` or a compiler (the build waits for disk space and for the downloads' approval, docs/cronet.md).
// Places still to confirm against the compiler are marked "UNVERIFIED". Once built, its conformance test is the
// crate's contract, run against the library:
//
//   LILYFRAME_CRONET=out/lfnet/liblfnet.dylib cargo test --test abi --test real
//
// Shape: one network thread per engine (a base::Thread with an IO message pump) owns the URLRequestContext and every
// URLRequest. A caller's lfnet_request is shared between the caller's threads and that thread: its state sits under
// one lock with a condition variable, and the network side (a Job, the URLRequest::Delegate) only ever reaches it
// through that lock. Caller calls that change the request (resume, cancel, read past the high water, destroy) post
// a task to the network thread.
//
// What the library does not do (lfnet.h says it, this file is where it is true):
// - no user agent: the context has none (URLRequestContextBuilder's default is empty), and URLRequestHttpJob's
//   empty User-Agent is taken back out by NoAgentNetworkDelegate; a caller's own goes out as given;
// - no cookies: the context has no cookie store (SetCookieStore(nullptr)) and every request disallows credentials,
//   so the Cookie header is the caller's and Set-Cookie lines only come back;
// - no redirect followed: OnReceivedRedirect defers it, gives the 3xx as the head and ends the request;
// - no certificate check off: OnSSLCertificateError cancels with Chromium's certificate error, always;
// - no credentials asked for: the Delegate's defaults cancel authentication (the 401 or 407 is the head) and fail a
//   client certificate request with ERR_SSL_CLIENT_AUTH_CERT_NEEDED;
// - no reports sent anywhere: no Reporting or Network Error Logging policy is set.

#include "lilyframe/net/lfnet.h"

#include <stdint.h>
#include <string.h>

#include <algorithm>
#include <atomic>
#include <deque>
#include <limits>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#include "base/at_exit.h"
#include "base/check.h"
#include "base/command_line.h"
#include "base/compiler_specific.h"
#include "base/containers/span.h"
#include "base/feature_list.h"
#include "base/files/file_path.h"
#include "base/functional/bind.h"
#include "base/memory/raw_ptr.h"
#include "base/memory/raw_ptr_exclusion.h"
#include "base/memory/ref_counted.h"
#include "base/memory/weak_ptr.h"
#include "base/no_destructor.h"
#include "base/strings/string_util.h"
#include "base/supports_user_data.h"
#include "base/synchronization/condition_variable.h"
#include "base/synchronization/lock.h"
#include "base/synchronization/waitable_event.h"
#include "base/task/sequenced_task_runner.h"
#include "base/task/single_thread_task_runner.h"
#include "base/task/thread_pool.h"
#include "base/task/thread_pool/thread_pool_instance.h"
#include "base/thread_annotations.h"
#include "base/threading/thread.h"
#include "base/time/time.h"
#include "base/timer/timer.h"
#include "build/build_config.h"
#include "lilyframe/net/lfnet_version.h"
#include "net/base/elements_upload_data_stream.h"
#include "net/base/io_buffer.h"
#include "net/base/ip_address.h"
#include "net/base/ip_endpoint.h"
#include "net/base/load_flags.h"
#include "net/base/net_errors.h"
#include "net/base/network_change_notifier.h"
#include "net/base/network_delegate_impl.h"
#include "net/base/network_handle.h"
#include "net/base/proxy_chain.h"
#include "net/base/transport_info.h"
#include "net/base/upload_bytes_element_reader.h"
#include "net/base/upload_progress.h"
#include "net/cookies/cookie_store.h"
#include "net/http/http_connection_info.h"
#include "net/http/http_network_session.h"
#include "net/http/http_request_headers.h"
#include "net/http/http_response_headers.h"
#include "net/http/http_util.h"
#include "net/proxy_resolution/proxy_config.h"
#include "net/proxy_resolution/proxy_config_service.h"
#include "net/proxy_resolution/proxy_config_service_fixed.h"
#include "net/proxy_resolution/proxy_config_with_annotation.h"
#include "net/ssl/ssl_info.h"
#include "net/traffic_annotation/network_traffic_annotation.h"
#include "net/url_request/redirect_info.h"
#include "net/url_request/referrer_policy.h"
#include "net/url_request/url_request.h"
#include "net/url_request/url_request_context.h"
#include "net/url_request/url_request_context_builder.h"
#include "url/gurl.h"

namespace lilyframe_net {
class Job;
}  // namespace lilyframe_net

// ---- The shared state of a request: the caller's threads and the network thread, under `lock`. ----

namespace lilyframe_net {
namespace {

// What the network side reads at a time, and how much body it holds for a slow reader before it stops reading.
constexpr int kChunk = 64 * 1024;
constexpr size_t kHighWater = 1 << 20;
// How often the upload's progress is looked at while it goes out (as Cronet did).
constexpr base::TimeDelta kUploadPoll = base::Milliseconds(100);

// Headers the transport writes itself and takes from the caller's if given (HttpNetworkTransaction merges the
// caller's over its own): refused, the request's framing is Chromium's. Same list as the stand-in's.
constexpr std::string_view kTransportHeaders[] = {"Host",     "Connection", "Content-Length",
                                                  "Transfer-Encoding", "Keep-Alive", "Proxy-Connection",
                                                  "TE",       "Trailer",    "Upgrade"};

const net::NetworkTrafficAnnotationTag kAnnotation = net::DefineNetworkTrafficAnnotation("lilyframe_net", R"(
    semantics {
      sender: "lfnet, LilyFrame's network library"
      description:
        "A request the application embedding the library made, through lfnet.h. The library adds nothing of its "
        "own: no user agent, no cookie, no referrer."
      trigger: "The application's own code."
      data: "What the application sends."
      destination: OTHER
      destination_other: "Whatever the application asks for."
    }
    policy {
      cookies_allowed: NO
      setting: "The application decides."
      policy_exception_justification: "Not part of Chrome."
    })");

// The caller's error buffer: UTF-8, cut to its capacity without splitting a character, NUL-terminated.
void WriteError(char* error, size_t capacity, std::string_view message) {
  if (!error || capacity == 0) {
    return;
  }
  // SAFETY: lfnet.h: a non-NULL `error` has room for `capacity` bytes.
  base::span<char> out = UNSAFE_BUFFERS(base::span(error, capacity));
  size_t n = std::min(message.size(), capacity - 1);
  while (n > 0 && n < message.size() && (static_cast<unsigned char>(message[n]) & 0xC0) == 0x80) {
    --n;
  }
  out.copy_prefix_from(base::span(message).first(n));
  out[n] = '\0';
}

int Refuse(char* error, size_t capacity, int net_error, std::string_view message) {
  WriteError(error, capacity, message);
  return net_error;
}

// A structure the caller passed with its `size`: the fields past what it knows stay zero (Chromium's defaults).
template <typename T>
T ReadSized(const T* in) {
  T out{};
  if (in) {
    // SAFETY: lfnet.h: `in` is the caller's version of T, `in->size` bytes long; no more than sizeof(T) are read.
    base::span<const uint8_t> given = UNSAFE_BUFFERS(
        base::span(reinterpret_cast<const uint8_t*>(in), std::min<size_t>(in->size, sizeof(T))));
    base::byte_span_from_ref(out).copy_prefix_from(given);
  }
  return out;
}

std::string_view View(const char* data, size_t len) {
  return data && len ? std::string_view(data, len) : std::string_view();
}

uint8_t ViaOf(net::TransportType type) {
  switch (type) {
    case net::TransportType::kDirect:
      return LFNET_VIA_DIRECT;
    case net::TransportType::kProxied:
      return LFNET_VIA_PROXY;
    case net::TransportType::kCached:
      return LFNET_VIA_CACHE;
    case net::TransportType::kCachedFromProxy:
      return LFNET_VIA_CACHE_FROM_PROXY;
  }
  return LFNET_VIA_PROXY;
}

lfnet_endpoint EndpointOf(const net::IPEndPoint& at, uint8_t via) {
  lfnet_endpoint e{};
  e.via = via;
  e.port = at.port();
  const net::IPAddress& ip = at.address();
  if (ip.IsIPv4()) {
    e.family = 4;
  } else if (ip.IsIPv6()) {
    e.family = 6;
  } else {
    return e;  // not known: family 0
  }
  base::span(e.address).copy_prefix_from(ip.bytes().span());  // 4 or 16 bytes
  return e;
}

// The head, owned: lfnet_head points into it and lives as long as the request.
struct HeadStore {
  std::string status_text, url, protocol, location;
  bool redirect = false;
  std::vector<std::pair<std::string, std::string>> lines;
  std::vector<lfnet_header> headers;
  lfnet_head raw{};

  // Points `raw` at the strings above. Called once, when nothing more is added.
  void Seal() {
    auto bytes = [](const std::string& s) { return lfnet_bytes{s.data(), s.size()}; };
    headers.clear();
    for (const auto& [name, value] : lines) {
      headers.push_back({name.data(), name.size(), value.data(), value.size()});
    }
    raw.status_text = bytes(status_text);
    raw.url = bytes(url);
    raw.protocol = bytes(protocol);
    raw.location = redirect ? bytes(location) : lfnet_bytes{nullptr, 0};
    raw.headers = headers.empty() ? nullptr : headers.data();
    raw.header_count = headers.size();
  }
};

// The marker of a request whose caller gave its own User-Agent, read by NoAgentNetworkDelegate.
const char kCallerAgentKey = 0;
struct CallerAgent : public base::SupportsUserData::Data {};

}  // namespace
}  // namespace lilyframe_net

struct lfnet_engine {
  std::unique_ptr<base::Thread> network;
  // Network thread only.
  std::unique_ptr<net::URLRequestContext> context;
  // Requests started and not destroyed.
  std::atomic<int> live{0};
};

struct lfnet_request : public base::RefCountedThreadSafe<lfnet_request> {
  // Both out of line, after Job: a member's destructor is instantiated where the constructor is defined too.
  explicit lfnet_request(lfnet_engine* e);

  base::Lock lock;
  base::ConditionVariable changed{&lock};
  // Waiting for lfnet_request_resume (LFNET_REQUEST_PAUSE_ON_CONNECT).
  bool paused GUARDED_BY(lock) = false;
  bool progress_news GUARDED_BY(lock) = false;
  uint64_t sent GUARDED_BY(lock) = 0;
  uint64_t total GUARDED_BY(lock) = 0;
  std::optional<lfnet_endpoint> endpoint GUARDED_BY(lock);
  std::unique_ptr<lilyframe_net::HeadStore> head GUARDED_BY(lock);
  // The body not read yet: chunks as they came, the first one read from `offset`.
  std::deque<std::string> body GUARDED_BY(lock);
  size_t offset GUARDED_BY(lock) = 0;
  size_t buffered GUARDED_BY(lock) = 0;
  // The network side stopped reading at the high water; the reader that makes room asks it to go on.
  bool stalled GUARDED_BY(lock) = false;
  // The body's end arrived (or the head was a redirect's).
  bool end GUARDED_BY(lock) = false;
  // The net error that ended the request, 0 while none did.
  int error GUARDED_BY(lock) = 0;

  bool Ended() const EXCLUSIVE_LOCKS_REQUIRED(lock) { return error != 0 || end; }

  // The caller's notify, held while it runs so that destroy waits for one in progress.
  base::Lock notify_lock;
  void (*notify)(void*) GUARDED_BY(notify_lock) = nullptr;
  // The caller's opaque value, handed back to its notify and never dereferenced: it may not even be a pointer.
  RAW_PTR_EXCLUSION void* notify_context GUARDED_BY(notify_lock) = nullptr;

  const raw_ptr<lfnet_engine> engine;
  // Network thread only: created by lfnet_request_start's task, deleted by lfnet_request_destroy's.
  std::unique_ptr<lilyframe_net::Job> job;

  // Wakes the waiter and calls the caller's notify: after every change, never under `lock`.
  void News() LOCKS_EXCLUDED(lock) {
    {
      base::AutoLock hold(lock);
      changed.Broadcast();
    }
    base::AutoLock hold(notify_lock);
    if (notify) {
      notify(notify_context);
    }
  }

  // Ends the request with `net_error` unless it already ended; true if this ended it.
  bool Fail(int net_error) LOCKS_EXCLUDED(lock) {
    {
      base::AutoLock hold(lock);
      if (Ended()) {
        return false;
      }
      error = net_error;
      paused = false;
      progress_news = false;
      // A cancelled request's reads fail at once: what it held is dropped.
      if (net_error == net::ERR_ABORTED) {
        body.clear();
        offset = 0;
        buffered = 0;
      }
    }
    News();
    return true;
  }

  // Posts `task` to the network thread, keeping this request alive until it ran.
  void Post(base::OnceCallback<void(lfnet_request*)> task) {
    engine->network->task_runner()->PostTask(
        FROM_HERE, base::BindOnce([](scoped_refptr<lfnet_request> r,
                                     base::OnceCallback<void(lfnet_request*)> t) { std::move(t).Run(r.get()); },
                                  base::WrapRefCounted(this), std::move(task)));
  }

 private:
  friend class base::RefCountedThreadSafe<lfnet_request>;
  ~lfnet_request();
};

// ---- The network side ----

namespace lilyframe_net {
namespace {

// Takes back the empty User-Agent URLRequestHttpJob adds to every request when the context has no user agent
// (StartTransaction sets it if missing, empty here); a caller's own, empty or not, stays.
class NoAgentNetworkDelegate final : public net::NetworkDelegateImpl {
 private:
  int OnBeforeStartTransaction(net::URLRequest* request,
                               const net::HttpRequestHeaders& headers,
                               OnBeforeStartTransactionCallback callback) override {
    if (request->GetUserData(&kCallerAgentKey) || !headers.HasHeader(net::HttpRequestHeaders::kUserAgent)) {
      return net::OK;
    }
    net::HttpRequestHeaders without = headers;
    without.RemoveHeader(net::HttpRequestHeaders::kUserAgent);
    // Changed headers only go back through the callback, which must not run before this returns
    // (URLRequestHttpJob::StartTransaction). It is bound to the job's weak pointer: a request cancelled meanwhile
    // drops it.
    base::SequencedTaskRunner::GetCurrentDefault()->PostTask(
        FROM_HERE, base::BindOnce(std::move(callback), net::OK,
                                  std::optional<net::HttpRequestHeaders>(std::move(without))));
    return net::ERR_IO_PENDING;
  }
};

}  // namespace

// One request on the network thread: its URLRequest, and the URLRequest::Delegate that feeds the shared state.
class Job final : public net::URLRequest::Delegate {
 public:
  struct Params {
    GURL url;
    std::string method;
    net::HttpRequestHeaders headers;
    // Kept apart: URLRequestHttpJob removes a Referer header and writes URLRequest::referrer() instead.
    std::optional<std::string> referrer;
    bool caller_agent = false;
    std::vector<char> body;
    uint32_t flags = 0;
  };

  explicit Job(lfnet_request* shared) : shared_(shared) {}
  Job(const Job&) = delete;
  Job& operator=(const Job&) = delete;
  ~Job() override = default;

  void Start(net::URLRequestContext* context, Params p) {
    {
      base::AutoLock hold(shared_->lock);
      if (shared_->Ended()) {  // cancelled before this task ran
        done_ = true;
        return;
      }
    }
    pause_ = p.flags & LFNET_REQUEST_PAUSE_ON_CONNECT;
    request_ = context->CreateRequest(p.url, net::DEFAULT_PRIORITY, this, kAnnotation,
                                      net::handles::kInvalidNetworkHandle);
    request_->set_method(p.method);
    // No credentials of the library's: no cookie, no client certificate, no HTTP authentication. It also sets
    // LOAD_DO_NOT_SAVE_COOKIES, which SetLoadFlags below must keep (it CHECKs).
    request_->set_disallow_credentials();
    int load_flags = request_->load_flags();
    if (p.flags & LFNET_REQUEST_BYPASS_CACHE) {
      load_flags |= net::LOAD_DISABLE_CACHE;
    }
    request_->SetLoadFlags(load_flags);
    request_->SetExtraRequestHeaders(p.headers);
    if (p.referrer) {
      request_->SetReferrer(*p.referrer);
      // The policy is the caller's: URLRequest::Start checks the referrer against this one and clears it on a
      // mismatch, and the default clears an https: referrer on an http: request.
      request_->set_referrer_policy(net::ReferrerPolicy::NEVER_CLEAR);
    }
    if (p.caller_agent) {
      request_->SetUserData(&kCallerAgentKey, std::make_unique<CallerAgent>());
    }
    if (!p.body.empty()) {
      {
        base::AutoLock hold(shared_->lock);
        shared_->total = p.body.size();
      }
      // The reader takes the vector's contents.
      request_->set_upload(net::ElementsUploadDataStream::CreateWithReader(
          std::make_unique<net::UploadOwnedBytesElementReader>(&p.body)));
      upload_timer_.Start(FROM_HERE, kUploadPoll, base::BindRepeating(&Job::PollUpload, base::Unretained(this)));
    }
    request_->Start();
  }

  // lfnet_request_resume's answer to a pause.
  void Resume(int result) {
    if (connected_) {
      std::move(connected_).Run(result);
    }
  }

  // A reader made room below the high water.
  void ReadMore() {
    if (!done_ && !reading_ && request_) {
      Read();
    }
  }

  // lfnet_request_cancel and lfnet_request_destroy (the shared state already says ERR_ABORTED).
  void Cancel() {
    done_ = true;
    connected_.Reset();
    upload_timer_.Stop();
    request_.reset();
  }

  // net::URLRequest::Delegate

  int OnConnected(net::URLRequest* request,
                  const net::TransportInfo& info,
                  net::CompletionOnceCallback callback) override {
    transport_ = info;
    {
      base::AutoLock hold(shared_->lock);
      if (shared_->Ended()) {
        return net::ERR_ABORTED;
      }
      shared_->endpoint = EndpointOf(info.endpoint, ViaOf(info.type));
      if (!pause_) {
        return net::OK;
      }
      shared_->paused = true;
    }
    // Called again for each connection the request uses: each one waits for its own answer.
    connected_ = std::move(callback);
    shared_->News();
    return net::ERR_IO_PENDING;
  }

  void OnReceivedRedirect(net::URLRequest* request,
                          const net::RedirectInfo& redirect_info,
                          bool* defer_redirect) override {
    // Not followed: the 3xx is the head and the request ends. The URLRequest is released once this returns.
    *defer_redirect = true;
    Publish(redirect_info.status_code, redirect_info.new_url.spec());
    {
      base::AutoLock hold(shared_->lock);
      shared_->end = true;
    }
    shared_->News();
    Done();
  }

  void OnSSLCertificateError(net::URLRequest* request,
                             int net_error,
                             const net::SSLInfo& ssl_info,
                             bool fatal) override {
    // Never continued past: the request fails with Chromium's certificate error (the default would say ERR_ABORTED).
    request->CancelWithSSLError(net_error, ssl_info);
  }

  void OnResponseStarted(net::URLRequest* request, int net_error) override {
    if (net_error != net::OK) {
      Finish(net_error);
      return;
    }
    Publish(request->GetResponseCode(), std::nullopt);
    Read();
  }

  void OnReadCompleted(net::URLRequest* request, int bytes_read) override {
    reading_ = false;
    if (Took(bytes_read)) {
      Read();
    }
  }

 private:
  // Reads while the reader keeps up.
  void Read() {
    while (!done_ && !reading_) {
      {
        base::AutoLock hold(shared_->lock);
        if (shared_->buffered >= kHighWater) {
          shared_->stalled = true;
          return;
        }
      }
      if (!buffer_) {
        buffer_ = base::MakeRefCounted<net::IOBufferWithSize>(kChunk);
      }
      int n = request_->Read(buffer_.get(), kChunk);
      if (n == net::ERR_IO_PENDING) {
        reading_ = true;
        return;
      }
      if (!Took(n)) {
        return;
      }
    }
  }

  // What a read gave: bytes, the end (0) or an error. False when reading stops.
  bool Took(int n) {
    if (n < 0) {
      Finish(n);
      return false;
    }
    {
      base::AutoLock hold(shared_->lock);
      if (shared_->Ended()) {
        return false;
      }
      if (n == 0) {
        shared_->end = true;
      } else {
        shared_->body.emplace_back(buffer_->data(), static_cast<size_t>(n));
        shared_->buffered += static_cast<size_t>(n);
      }
    }
    shared_->News();
    if (n == 0) {
      Done();
      return false;
    }
    return true;
  }

  // The head, from the URLRequest as it stands (a redirect's, or the final response's).
  void Publish(int status, std::optional<std::string> location) {
    upload_timer_.Stop();
    PollUpload();  // the last progress, reported before the head (lfnet.h)
    auto store = std::make_unique<HeadStore>();
    store->raw.status = status;
    store->raw.was_cached = request_->was_cached() ? 1 : 0;
    if (const net::HttpResponseHeaders* headers = request_->response_headers()) {
      store->status_text = headers->GetStatusText();
      size_t iter = 0;
      std::string name, value;
      while (headers->EnumerateHeaderLines(&iter, &name, &value)) {
        store->lines.emplace_back(name, value);
      }
    }
    store->url = request_->url().spec();
    const net::HttpResponseInfo& info = request_->response_info();
    store->protocol = !info.alpn_negotiated_protocol.empty() && info.alpn_negotiated_protocol != "unknown"
                          ? info.alpn_negotiated_protocol
                          : std::string(net::HttpConnectionInfoToString(info.connection_info));
    if (location) {
      store->redirect = true;
      store->location = std::move(*location);
    }
    // Where it came from: the connection's TransportInfo (the cache reports one too, as kCached), else the response's
    // endpoint, for the one head that comes without a connection: an internal redirect (an HSTS upgrade).
    store->raw.remote = transport_ ? EndpointOf(transport_->endpoint, ViaOf(transport_->type))
                                   : EndpointOf(request_->GetResponseRemoteEndpoint(),
                                                request_->proxy_chain().is_direct() ? LFNET_VIA_DIRECT
                                                                                    : LFNET_VIA_PROXY);
    store->Seal();
    {
      base::AutoLock hold(shared_->lock);
      if (shared_->Ended()) {
        return;
      }
      shared_->endpoint = store->raw.remote;
      shared_->head = std::move(store);
    }
    shared_->News();
  }

  void PollUpload() {
    if (!request_) {
      return;
    }
    net::UploadProgress p = request_->GetUploadProgress();
    {
      base::AutoLock hold(shared_->lock);
      // None after the head: wait_head returns LFNET_OK again once it did.
      if (shared_->Ended() || shared_->head || p.position() == shared_->sent) {
        return;
      }
      shared_->sent = p.position();
      shared_->total = p.size();
      shared_->progress_news = true;
    }
    shared_->News();
  }

  void Finish(int net_error) {
    shared_->Fail(net_error);
    Done();
  }

  // Nothing more comes from the network: the URLRequest goes, once the callback that said so has returned.
  void Done() {
    done_ = true;
    upload_timer_.Stop();
    connected_.Reset();
    base::SequencedTaskRunner::GetCurrentDefault()->PostTask(
        FROM_HERE, base::BindOnce(&Job::Release, weak_.GetWeakPtr()));
  }

  void Release() { request_.reset(); }

  const raw_ptr<lfnet_request> shared_;  // owns this job and outlives it
  std::unique_ptr<net::URLRequest> request_;
  bool pause_ = false;
  bool reading_ = false;
  bool done_ = false;
  net::CompletionOnceCallback connected_;
  std::optional<net::TransportInfo> transport_;
  scoped_refptr<net::IOBufferWithSize> buffer_;
  base::RepeatingTimer upload_timer_;
  base::WeakPtrFactory<Job> weak_{this};
};

namespace {

// Chromium's //base, once per process. The library links its own copy, symbols hidden, so nothing is shared with
// the host or with another Chromium in the process (lilyframe_cronet loads one library per process anyway). As
// Cronet's cronet_global_state_stubs.cc does.
void EnsureProcess() {
  static const bool started = [] {
    // Leaked on purpose: //base's singletons are torn down with the process, never before.
    new base::AtExitManager;
    // //base reads the process's command line (its switches, the feature list's). The host's is not Chromium's: an
    // empty one, as Cronet initializes it. The library's copy of //base is its own, so this touches no other.
    if (!base::CommandLine::InitializedForCurrentProcess()) {
      base::CommandLine::Init(0, nullptr);
    }
    // Chromium's defaults. No feature gates zstd at 159: set_enable_zstd alone puts it in Accept-Encoding
    // (HttpRequestHeaders::SetAcceptEncodingIfMissing).
    base::FeatureList::InitInstance(std::string(), std::string());
    base::ThreadPoolInstance::CreateAndStartWithDefaultParams("lfnet");
    // The network change notifier, one per process, on a thread of its own that lives as long (connection
    // migration, QUIC on a new network, the system proxy reloaded).
    static base::NoDestructor<scoped_refptr<base::SingleThreadTaskRunner>> notifier_thread(
        base::ThreadPool::CreateSingleThreadTaskRunner({base::MayBlock()},
                                                       base::SingleThreadTaskRunnerThreadMode::DEDICATED));
    base::WaitableEvent created;
    (*notifier_thread)->PostTask(FROM_HERE, base::BindOnce(
                                                [](base::WaitableEvent* created) {
                                                  static base::NoDestructor<std::unique_ptr<net::NetworkChangeNotifier>>
                                                      notifier(net::NetworkChangeNotifier::CreateIfNeeded());
                                                  created->Signal();
                                                },
                                                &created));
    // Before the first context: //net reads the connection type from it.
    created.Wait();
    return true;
  }();
  (void)started;
}

// The engine's options as a context. Network thread.
std::unique_ptr<net::URLRequestContext> BuildContext(const lfnet_engine_options& o,
                                                     std::unique_ptr<net::ProxyConfigService> proxy) {
  net::URLRequestContextBuilder builder;
  // No user agent and no Accept-Language: the builder's defaults are empty, and nothing here sets them.
  builder.set_network_delegate(std::make_unique<NoAgentNetworkDelegate>());
  builder.SetCookieStore(nullptr);
  builder.set_proxy_config_service(std::move(proxy));
  builder.set_enable_brotli(!(o.flags & LFNET_ENGINE_NO_BROTLI));
  builder.set_enable_zstd(!(o.flags & LFNET_ENGINE_NO_ZSTD));
  net::HttpNetworkSessionParams session;
  session.enable_http2 = !(o.flags & LFNET_ENGINE_NO_HTTP2);
  session.enable_quic = !(o.flags & LFNET_ENGINE_NO_QUIC);
  builder.set_http_network_session_params(session);
  const int max_size = static_cast<int>(std::min<uint64_t>(o.cache_max_bytes, std::numeric_limits<int>::max()));
  base::FilePath storage = o.storage_path ? base::FilePath::FromUTF8Unsafe(o.storage_path) : base::FilePath();
  switch (o.cache_mode) {
    case LFNET_CACHE_MEMORY: {
      net::URLRequestContextBuilder::HttpCacheParams cache;
      cache.type = net::URLRequestContextBuilder::HttpCacheParams::IN_MEMORY;
      cache.max_size = max_size;
      builder.EnableHttpCache(cache);
      break;
    }
    case LFNET_CACHE_DISK: {
      net::URLRequestContextBuilder::HttpCacheParams cache;
      cache.type = net::URLRequestContextBuilder::HttpCacheParams::DISK;
      cache.path = storage.Append(FILE_PATH_LITERAL("Cache"));
      cache.max_size = max_size;
      builder.EnableHttpCache(cache);
      break;
    }
    default:
      builder.DisableHttpCache();
  }
  if (!storage.empty()) {
    // HSTS entries the servers set, kept for the next run.
    builder.set_transport_security_persister_file_path(storage.Append(FILE_PATH_LITERAL("TransportSecurity")));
  }
  return builder.Build();
}

// The proxy settings as a config service, or a net error and why.
int ProxyService(const lfnet_engine_options& o,
                 scoped_refptr<base::SingleThreadTaskRunner> network,
                 std::unique_ptr<net::ProxyConfigService>* out,
                 std::string* why) {
  net::ProxyConfig config;
  switch (o.proxy_mode) {
    case LFNET_PROXY_SYSTEM:
      *out = net::ProxyConfigService::CreateSystemProxyConfigService(network);
      return net::OK;
    case LFNET_PROXY_DIRECT:
      config = net::ProxyConfig::CreateDirect();
      break;
    case LFNET_PROXY_FIXED:
      if (!o.proxy_rules || !*o.proxy_rules) {
        *why = "LFNET_PROXY_FIXED needs proxy_rules";
        return net::ERR_INVALID_ARGUMENT;
      }
      config.proxy_rules().ParseFromString(o.proxy_rules);
      if (config.proxy_rules().empty()) {
        *why = std::string("proxy_rules: not Chromium's syntax: ") + o.proxy_rules;
        return net::ERR_INVALID_ARGUMENT;
      }
      if (o.proxy_bypass) {
        config.proxy_rules().bypass_rules.ParseFromString(o.proxy_bypass);
      }
      break;
    case LFNET_PROXY_PAC: {
#if BUILDFLAG(IS_LINUX) || BUILDFLAG(IS_CHROMEOS)
      // Chromium evaluates PAC scripts with V8 here (no system evaluator), which this library does not carry: say
      // so rather than going direct.
      *why = "PAC scripts need V8 on this platform, which lfnet does not carry";
      return net::ERR_NOT_IMPLEMENTED;
#else
      GURL pac(o.pac_url ? o.pac_url : "");
      if (!pac.is_valid()) {
        *why = "LFNET_PROXY_PAC needs pac_url, an absolute URL";
        return net::ERR_INVALID_URL;
      }
      config = net::ProxyConfig::CreateFromCustomPacURL(pac);
      break;
#endif
    }
    default:
      *why = "proxy_mode: not an LFNET_PROXY_* value";
      return net::ERR_INVALID_ARGUMENT;
  }
  *out = std::make_unique<net::ProxyConfigServiceFixed>(net::ProxyConfigWithAnnotation(config, kAnnotation));
  return net::OK;
}

bool IsTransportHeader(std::string_view name) {
  for (std::string_view t : kTransportHeaders) {
    if (base::EqualsCaseInsensitiveASCII(name, t)) {
      return true;
    }
  }
  return false;
}

}  // namespace
}  // namespace lilyframe_net

lfnet_request::lfnet_request(lfnet_engine* e) : engine(e) {}

lfnet_request::~lfnet_request() {
  DCHECK(!job);
}

using lilyframe_net::Job;

// ---- The library ----

extern "C" {

LFNET_EXPORT uint32_t lfnet_abi_version(void) {
  return LFNET_ABI_VERSION;
}

LFNET_EXPORT const char* lfnet_chromium_version(void) {
  return LFNET_CHROMIUM_VERSION;  // lfnet_version.h, from //chrome/VERSION
}

LFNET_EXPORT const char* lfnet_error_name(int net_error) {
  switch (net_error) {
#define NET_ERROR(label, value) \
  case value:                   \
    return "ERR_" #label;
#include "net/base/net_error_list.h"
#undef NET_ERROR
  }
  return nullptr;
}

// ---- Engines ----

LFNET_EXPORT int lfnet_engine_create(const lfnet_engine_options* options,
                                     lfnet_engine** engine,
                                     char* error,
                                     size_t error_capacity) {
  using namespace lilyframe_net;
  if (!engine) {
    return Refuse(error, error_capacity, net::ERR_INVALID_ARGUMENT, "a null result");
  }
  *engine = nullptr;
  lfnet_engine_options o = ReadSized(options);
  if (o.cache_mode == LFNET_CACHE_DISK && (!o.storage_path || !*o.storage_path)) {
    return Refuse(error, error_capacity, net::ERR_INVALID_ARGUMENT, "LFNET_CACHE_DISK needs storage_path");
  }
  if (o.cache_mode > LFNET_CACHE_DISK) {
    return Refuse(error, error_capacity, net::ERR_INVALID_ARGUMENT, "cache_mode: not an LFNET_CACHE_* value");
  }
  EnsureProcess();

  auto e = std::make_unique<lfnet_engine>();
  e->network = std::make_unique<base::Thread>("lfnet-network");
  if (!e->network->StartWithOptions(base::Thread::Options(base::MessagePumpType::IO, 0))) {
    return Refuse(error, error_capacity, net::ERR_FAILED, "the network thread did not start");
  }
  // The proxy settings and the context are made, used and destroyed on the network thread (the system's proxy
  // settings service watches the system from there).
  struct Outcome {
    int rv = net::OK;
    std::string why;
  } outcome;
  base::WaitableEvent built;
  e->network->task_runner()->PostTask(
      FROM_HERE, base::BindOnce(
                     [](lfnet_engine* e, lfnet_engine_options o, Outcome* outcome, base::WaitableEvent* built) {
                       std::unique_ptr<net::ProxyConfigService> proxy;
                       outcome->rv = ProxyService(o, e->network->task_runner(), &proxy, &outcome->why);
                       if (outcome->rv == net::OK) {
                         e->context = BuildContext(o, std::move(proxy));
                       }
                       built->Signal();
                     },
                     e.get(), o, &outcome, &built));
  built.Wait();
  if (outcome.rv != net::OK) {
    return Refuse(error, error_capacity, outcome.rv, outcome.why);
  }
  if (!e->context) {
    return Refuse(error, error_capacity, net::ERR_FAILED, "Chromium's network context did not start");
  }
  *engine = e.release();
  return net::OK;
}

LFNET_EXPORT int lfnet_engine_destroy(lfnet_engine* engine) {
  if (!engine) {
    return net::ERR_INVALID_ARGUMENT;
  }
  if (engine->live.load() > 0) {
    return LFNET_BUSY;
  }
  // The destroyed requests' jobs are deleted by tasks already posted, which run first.
  engine->network->task_runner()->PostTask(
      FROM_HERE, base::BindOnce([](lfnet_engine* e) { e->context.reset(); }, engine));
  engine->network->Stop();
  delete engine;
  return net::OK;
}

// ---- Requests ----

LFNET_EXPORT int lfnet_request_start(lfnet_engine* engine,
                                     const lfnet_request_options* options,
                                     lfnet_request** out,
                                     char* error,
                                     size_t error_capacity) {
  using namespace lilyframe_net;
  if (!engine || !options || !out) {
    return Refuse(error, error_capacity, net::ERR_INVALID_ARGUMENT, "a null engine, options or result");
  }
  *out = nullptr;
  lfnet_request_options o = ReadSized(options);
  if (!o.url) {
    return Refuse(error, error_capacity, net::ERR_INVALID_URL, "no URL");
  }
  Job::Params p;
  p.url = GURL(o.url);
  if (!p.url.is_valid()) {
    return Refuse(error, error_capacity, net::ERR_INVALID_URL, std::string("not a URL: ") + o.url);
  }
  if (!p.url.SchemeIsHTTPOrHTTPS()) {
    return Refuse(error, error_capacity, net::ERR_DISALLOWED_URL_SCHEME,
                  std::string("only http: and https: URLs: ") + o.url);
  }
  p.method = o.method ? o.method : "GET";
  if (!net::HttpUtil::IsToken(p.method)) {
    return Refuse(error, error_capacity, net::ERR_INVALID_ARGUMENT, "not a method: \"" + p.method + "\"");
  }
  // One value per name: a repeated name joins the first, ", " or "; " for Cookie (lfnet.h).
  std::vector<std::pair<std::string, std::string>> headers;
  // SAFETY: lfnet.h: a non-NULL `headers` points to `header_count` of them.
  const base::span<const lfnet_header> given_headers =
      o.headers ? UNSAFE_BUFFERS(base::span(o.headers, o.header_count)) : base::span<const lfnet_header>();
  for (const lfnet_header& h : given_headers) {
    std::string name(View(h.name, h.name_len));
    std::string value(View(h.value, h.value_len));
    if (!net::HttpUtil::IsValidHeaderName(name)) {
      return Refuse(error, error_capacity, net::ERR_INVALID_ARGUMENT,
                    "header \"" + name + "\": the name is not a token");
    }
    if (!net::HttpUtil::IsValidHeaderValue(value)) {
      return Refuse(error, error_capacity, net::ERR_INVALID_ARGUMENT,
                    "header \"" + name + "\": the value has a CR, LF or NUL");
    }
    if (IsTransportHeader(name)) {
      return Refuse(error, error_capacity, net::ERR_INVALID_ARGUMENT,
                    "header \"" + name + "\": the transport writes it itself");
    }
    if (base::EqualsCaseInsensitiveASCII(name, net::HttpRequestHeaders::kReferer)) {
      // Written by Chromium from URLRequest::SetReferrer: an http(s) URL, sent without credentials or fragment.
      if (p.referrer) {
        return Refuse(error, error_capacity, net::ERR_INVALID_ARGUMENT, "header \"" + name + "\": HTTP allows it once");
      }
      GURL referrer(value);
      if (!referrer.is_valid() || !referrer.SchemeIsHTTPOrHTTPS() || referrer.has_username() ||
          referrer.has_password()) {
        return Refuse(error, error_capacity, net::ERR_INVALID_ARGUMENT,
                      "header \"" + name + "\": not an http: or https: URL without credentials");
      }
      p.referrer = value;
      continue;
    }
    if (base::EqualsCaseInsensitiveASCII(name, net::HttpRequestHeaders::kUserAgent)) {
      p.caller_agent = true;
    }
    auto same = std::find_if(headers.begin(), headers.end(),
                             [&](const auto& h) { return base::EqualsCaseInsensitiveASCII(h.first, name); });
    if (same == headers.end()) {
      headers.emplace_back(std::move(name), std::move(value));
    } else {
      same->second += base::EqualsCaseInsensitiveASCII(name, "Cookie") ? "; " : ", ";
      same->second += value;
    }
  }
  for (auto& [name, value] : headers) {
    p.headers.SetHeader(name, value);
  }
  if (o.body && o.body_len) {
    // SAFETY: lfnet.h: a non-NULL `body` points to `body_len` bytes.
    const base::span<const char> given = UNSAFE_BUFFERS(base::span(static_cast<const char*>(o.body), o.body_len));
    p.body.assign(given.begin(), given.end());
  }
  p.flags = o.flags;

  auto request = base::MakeRefCounted<lfnet_request>(engine);
  {
    base::AutoLock hold(request->notify_lock);
    request->notify = o.notify;
    request->notify_context = o.notify_context;
  }
  engine->live.fetch_add(1);
  request->Post(base::BindOnce(
      [](Job::Params p, lfnet_request* r) {
        r->job = std::make_unique<Job>(r);
        r->job->Start(r->engine->context.get(), std::move(p));
      },
      std::move(p)));
  // The caller's reference, given back by lfnet_request_destroy.
  *out = request.get();
  request->AddRef();
  return net::OK;
}

LFNET_EXPORT int lfnet_request_wait_head(lfnet_request* r, uint32_t timeout_ms) {
  base::AutoLock hold(r->lock);
  const base::TimeTicks deadline = timeout_ms == LFNET_WAIT_FOREVER
                                       ? base::TimeTicks::Max()
                                       : base::TimeTicks::Now() + base::Milliseconds(timeout_ms);
  while (true) {
    // Progress not reported yet comes before the head (Fail clears it).
    if (r->progress_news) {
      r->progress_news = false;
      return LFNET_UPLOAD_PROGRESS;
    }
    if (r->head) {
      return LFNET_OK;
    }
    if (r->error) {
      return r->error;
    }
    if (r->paused) {
      return LFNET_CONNECTED;
    }
    if (deadline.is_max()) {
      r->changed.Wait();
      continue;
    }
    const base::TimeDelta left = deadline - base::TimeTicks::Now();
    if (!left.is_positive()) {
      return LFNET_PENDING;
    }
    r->changed.TimedWait(left);
  }
}

LFNET_EXPORT int lfnet_request_endpoint(lfnet_request* r, lfnet_endpoint* endpoint) {
  base::AutoLock hold(r->lock);
  if (!r->endpoint) {
    return LFNET_PENDING;
  }
  *endpoint = *r->endpoint;
  return LFNET_OK;
}

LFNET_EXPORT int lfnet_request_resume(lfnet_request* r, int result) {
  {
    base::AutoLock hold(r->lock);
    if (!r->paused) {
      return net::ERR_UNEXPECTED;
    }
    r->paused = false;
  }
  r->Post(base::BindOnce(
      [](int result, lfnet_request* r) {
        if (r->job) {
          r->job->Resume(result);
        }
      },
      result));
  return LFNET_OK;
}

LFNET_EXPORT int lfnet_request_upload_progress(lfnet_request* r, uint64_t* sent, uint64_t* total) {
  base::AutoLock hold(r->lock);
  *sent = r->sent;
  *total = r->total;
  return LFNET_OK;
}

LFNET_EXPORT const lfnet_head* lfnet_request_head(lfnet_request* r) {
  base::AutoLock hold(r->lock);
  return r->head ? &r->head->raw : nullptr;
}

LFNET_EXPORT int lfnet_request_read(lfnet_request* r,
                                    void* buffer,
                                    size_t capacity,
                                    size_t* got,
                                    uint32_t timeout_ms) {
  *got = 0;
  bool ask_for_more = false;
  int result;
  {
    base::AutoLock hold(r->lock);
    if (!r->head) {
      return r->error ? r->error : net::ERR_UNEXPECTED;
    }
    const base::TimeTicks deadline = timeout_ms == LFNET_WAIT_FOREVER
                                         ? base::TimeTicks::Max()
                                         : base::TimeTicks::Now() + base::Milliseconds(timeout_ms);
    while (true) {
      if (r->buffered > 0 || r->end) {
        result = LFNET_OK;
        break;
      }
      if (r->error) {
        return r->error;
      }
      if (deadline.is_max()) {
        r->changed.Wait();
        continue;
      }
      const base::TimeDelta left = deadline - base::TimeTicks::Now();
      if (!left.is_positive()) {
        return LFNET_PENDING;
      }
      r->changed.TimedWait(left);
    }
    // SAFETY: lfnet.h: `buffer` has room for `capacity` bytes.
    const base::span<char> out = UNSAFE_BUFFERS(base::span(static_cast<char*>(buffer), capacity));
    while (*got < capacity && !r->body.empty()) {
      const std::string& first = r->body.front();
      const size_t n = std::min(capacity - *got, first.size() - r->offset);
      out.subspan(*got, n).copy_from(base::span(first).subspan(r->offset, n));
      *got += n;
      r->offset += n;
      r->buffered -= n;
      if (r->offset == first.size()) {
        r->body.pop_front();
        r->offset = 0;
      }
    }
    if (r->stalled && r->buffered < lilyframe_net::kHighWater) {
      r->stalled = false;
      ask_for_more = true;
    }
  }
  if (ask_for_more) {
    r->Post(base::BindOnce([](lfnet_request* r) {
      if (r->job) {
        r->job->ReadMore();
      }
    }));
  }
  return result;
}

LFNET_EXPORT size_t lfnet_request_buffered(lfnet_request* r) {
  base::AutoLock hold(r->lock);
  return r->buffered;
}

LFNET_EXPORT void lfnet_request_cancel(lfnet_request* r) {
  if (r->Fail(net::ERR_ABORTED)) {
    r->Post(base::BindOnce([](lfnet_request* r) {
      if (r->job) {
        r->job->Cancel();
      }
    }));
  }
}

LFNET_EXPORT void lfnet_request_destroy(lfnet_request* r) {
  {
    // No notify after this returns, nor while it runs: the lock waits for one in progress.
    base::AutoLock hold(r->notify_lock);
    r->notify = nullptr;
  }
  r->Fail(net::ERR_ABORTED);
  // The job goes on the network thread. Posted before the count drops, so it runs before anything
  // lfnet_engine_destroy posts, and the engine's thread is still there to take it.
  r->Post(base::BindOnce([](lfnet_request* r) { r->job.reset(); }));
  r->engine->live.fetch_sub(1);
  r->Release();  // the caller's reference
}

}  // extern "C"
