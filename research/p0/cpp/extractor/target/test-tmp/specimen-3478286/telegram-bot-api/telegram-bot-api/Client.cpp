#include "Client.h"

namespace td {
Slice::Slice() = default;
Slice::Slice(const char *) {}
bool Slice::empty() const { return true; }
std::string Slice::str() const { return {}; }
Slice::operator bool() const { return false; }
Status Status::Error(int, const char *) { return {}; }
Status Status::OK() { return {}; }
bool Status::is_error() const { return false; }
Status::operator bool() const { return true; }
template <class T> Result<T>::Result() {}
template <class T> Result<T>::Result(Status) {}
}  // namespace td

#define TRY_RESULT_ASSIGN(dst, expr)      \
  do {                                     \
    auto _r = (expr);                      \
    if (!_r) return td::Status::Error(400, "x"); \
    dst = *_r;                             \
  } while (0)

namespace telegram_bot_api {

int32_t Client::get_integer_arg(const Query *query, td::Slice field_name, int32_t default_value,
                                int32_t min_value, int32_t max_value) {
  auto s_arg = query->arg(field_name);
  auto value = s_arg.empty() ? default_value : td::to_integer<int32_t>(s_arg);
  return td::clamp(value, min_value, max_value);
}

td::Result<td::Slice> Client::get_required_string_arg(const Query *query, td::Slice field_name) {
  auto s_arg = query->arg(field_name);
  if (s_arg.empty()) {
    return td::Status::Error(400, "caption required");
  }
  return s_arg;
}

td::Result<int64_t> Client::get_user_id(const Query *query, td::Slice field_name) {
  auto s_arg = query->arg(field_name);
  return td::to_integer<int64_t>(s_arg);
}

bool Client::to_bool(td::Slice value) {
  return value.str() == "true";
}

bool Client::init_methods() {
  methods_.emplace("getme", &Client::process_get_me_query);
  methods_.emplace("getchatmembercount", &Client::process_alias_query);
  methods_.emplace("getchatmemberscount", &Client::process_alias_query);
  methods_.emplace("getme", &Client::process_other_query);
  methods_.emplace("fake", &Client::process_fake_query);
  methods_.emplace("a", &Client::process_a_query);
  return true;
}

void Client::on_cmd(PromisedQueryPtr &query) {
  if (query->method() == "close") {
  }
}

td::Status Client::process_get_me_query(PromisedQueryPtr &query) {
  return td::Status::OK();
}

td::Status Client::process_alias_query(PromisedQueryPtr &query) {
  return td::Status::OK();
}

td::Status Client::process_other_query(PromisedQueryPtr &query) {
  return td::Status::OK();
}

td::Status Client::process_fake_query(PromisedQueryPtr &query) {
  int32_t limit = get_integer_arg(query.get(), "limit", 100, 1, 50);
  int32_t position = get_integer_arg(query.get(), "position", -1, 0, 9);
  (void)limit;
  (void)position;
  if (query->has_arg("text")) {
    auto caption = get_required_string_arg(query.get(), "caption");
    (void)caption;
  } else {
    auto fallback = query->arg("fallback");
    (void)fallback;
  }
  if (query->arg("chat_id").empty()) {
    return td::Status::Error(400, "bad");
  }
  auto made = td::make_object<td::td_api::sendMessage>();
  (void)made;
  td::Result<int64_t> uid;
  TRY_RESULT_ASSIGN(uid, get_user_id(query.get(), "chat_id"));
  auto check = [this](PromisedQueryPtr query) {
    return get_integer_arg(query.get(), "in_lambda", 0, 0, 9);
  };
  (void)check;
  int32_t timeout = get_integer_arg(query.get(), "timeout", 0, 0, LONG_POLL_MAX_TIMEOUT);
  (void)timeout;
  return td::Status::OK();
}

td::Status Client::process_a_query(PromisedQueryPtr &query) { return do_b(query); }

td::Status Client::do_b(PromisedQueryPtr &query) { return do_c(query); }

td::Status Client::do_c(PromisedQueryPtr &query) {
  auto deep = get_required_string_arg(query.get(), "deep_field");
  (void)deep;
  auto made = td::make_object<td::td_api::sendMessage>();
  (void)made;
  return do_d(query);
}

td::Status Client::do_d(PromisedQueryPtr &query) {
  auto deep = get_required_string_arg(query.get(), "too_deep");
  (void)deep;
  return td::Status::OK();
}

}  // namespace telegram_bot_api
