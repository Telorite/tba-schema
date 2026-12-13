#pragma once
#include <cstdint>
#include <map>
#include <memory>
#include <string>

namespace td {
using string = std::string;
struct Slice {
  Slice();
  Slice(const char *s);
  bool empty() const;
  bool operator==(const char *other) const;
  std::string str() const;
  operator bool() const;
};
template <class T> T to_integer(Slice);
template <class T> T clamp(T v, T lo, T hi);
struct Status {
  static Status Error(int code, const char *msg);
  static Status OK();
  bool is_error() const;
  explicit operator bool() const;
};
template <class T> struct Result {
  Result() {}
  Result(Status) {}
  Result(T) {}
  bool ok() const;
  T &operator*();
  explicit operator bool() const;
};
template <class T> struct object_ptr {};
namespace td_api {
struct sendMessage {};
struct Function {};
}  // namespace td_api
template <class T, class... A> object_ptr<T> make_object(A &&...);
struct JsonObjectScope {
  template <class V> void operator()(const char *key, V value);
};
struct JsonTrue {};
template <class T> struct JsonBool {
  JsonBool(T);
};
}  // namespace td

namespace telegram_bot_api {

class Query {
 public:
  td::Slice arg(td::Slice key) const;
  td::Slice method() const;
  bool has_arg(td::Slice key) const;
};

struct PromisedQueryPtr {
  Query *operator->() const;
  Query *get() const;
};

class Client {
 public:
  static constexpr int32_t LONG_POLL_MAX_TIMEOUT = 1 << 5;

  static int32_t get_integer_arg(const Query *query, td::Slice field_name, int32_t default_value,
                                 int32_t min_value, int32_t max_value);
  static td::Result<td::Slice> get_required_string_arg(const Query *query, td::Slice field_name);
  static td::Result<int64_t> get_user_id(const Query *query, td::Slice field_name);
  static bool to_bool(td::Slice value);

  td::Status process_fake_query(PromisedQueryPtr &query);
  td::Status process_a_query(PromisedQueryPtr &query);
  td::Status do_b(PromisedQueryPtr &query);
  td::Status do_c(PromisedQueryPtr &query);
  td::Status do_d(PromisedQueryPtr &query);
  td::Status process_get_me_query(PromisedQueryPtr &query);
  td::Status process_alias_query(PromisedQueryPtr &query);
  td::Status process_other_query(PromisedQueryPtr &query);
  bool init_methods();
  void on_cmd(PromisedQueryPtr &query);

  class JsonPhoto {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "photo");
      object("verified", td::JsonTrue());
      object("kind", flag_ ? "freeform" : "solid");
      object("id", user_id_);
      if (show_) {
        object("legacy_id", user_id_);
      } else {
        object("alt_id", user_id_);
      }
      object("name", name_);
    }
    bool flag_{false};
    bool show_{false};
    int64_t user_id_{0};
    td::string name_;
  };

 private:
  std::map<std::string, td::Status (Client::*)(PromisedQueryPtr &)> methods_;
};

}  // namespace telegram_bot_api
