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
struct Function {};
struct GenType0 {};
struct GenType1 {};
struct GenType2 {};
struct GenType3 {};
struct GenType4 {};
struct GenType5 {};
struct GenType6 {};
struct GenType7 {};
struct GenType8 {};
struct GenType9 {};
struct GenType10 {};
struct GenType11 {};
struct GenType12 {};
struct GenType13 {};
struct GenType14 {};
struct GenType15 {};
struct GenType16 {};
struct GenType17 {};
struct GenType18 {};
struct GenType19 {};
struct GenType20 {};
struct GenType21 {};
struct GenType22 {};
struct GenType23 {};
struct GenType24 {};
struct GenType25 {};
struct GenType26 {};
struct GenType27 {};
struct GenType28 {};
struct GenType29 {};
struct GenType30 {};
struct GenType31 {};
struct GenType32 {};
struct GenType33 {};
struct GenType34 {};
struct GenType35 {};
struct GenType36 {};
struct GenType37 {};
struct GenType38 {};
struct GenType39 {};
struct GenType40 {};
struct GenType41 {};
struct GenType42 {};
struct GenType43 {};
struct GenType44 {};
struct GenType45 {};
struct GenType46 {};
struct GenType47 {};
struct GenType48 {};
struct GenType49 {};
struct GenType50 {};
struct GenType51 {};
struct GenType52 {};
struct GenType53 {};
struct GenType54 {};
struct GenType55 {};
struct GenType56 {};
struct GenType57 {};
struct GenType58 {};
struct GenType59 {};
struct GenType60 {};
struct GenType61 {};
struct GenType62 {};
struct GenType63 {};
struct GenType64 {};
struct GenType65 {};
struct GenType66 {};
struct GenType67 {};
struct GenType68 {};
struct GenType69 {};
struct GenType70 {};
struct GenType71 {};
struct GenType72 {};
struct GenType73 {};
struct GenType74 {};
struct GenType75 {};
struct GenType76 {};
struct GenType77 {};
struct GenType78 {};
struct GenType79 {};

}  // namespace td_api
template <class T, class... A> object_ptr<T> make_object(A &&...);
struct JsonObjectScope {
  template <class V> void operator()(const char *key, V value);
};
struct JsonTrue {};
template <class T> struct JsonBool { JsonBool(T); };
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
  static int32_t get_integer_arg(const Query *query, td::Slice field_name, int32_t default_value,
                                 int32_t min_value, int32_t max_value);
  static td::Result<td::Slice> get_required_string_arg(const Query *query, td::Slice field_name);
  static bool to_bool(td::Slice value);
  bool init_methods();
  td::Status process_gen0_query(PromisedQueryPtr &query);
  td::Status process_gen1_query(PromisedQueryPtr &query);
  td::Status process_gen2_query(PromisedQueryPtr &query);
  td::Status process_gen3_query(PromisedQueryPtr &query);
  td::Status process_gen4_query(PromisedQueryPtr &query);
  td::Status process_gen5_query(PromisedQueryPtr &query);
  td::Status process_gen6_query(PromisedQueryPtr &query);
  td::Status process_gen7_query(PromisedQueryPtr &query);
  td::Status process_gen8_query(PromisedQueryPtr &query);
  td::Status process_gen9_query(PromisedQueryPtr &query);
  td::Status process_gen10_query(PromisedQueryPtr &query);
  td::Status process_gen11_query(PromisedQueryPtr &query);
  td::Status process_gen12_query(PromisedQueryPtr &query);
  td::Status process_gen13_query(PromisedQueryPtr &query);
  td::Status process_gen14_query(PromisedQueryPtr &query);
  td::Status process_gen15_query(PromisedQueryPtr &query);
  td::Status process_gen16_query(PromisedQueryPtr &query);
  td::Status process_gen17_query(PromisedQueryPtr &query);
  td::Status process_gen18_query(PromisedQueryPtr &query);
  td::Status process_gen19_query(PromisedQueryPtr &query);
  td::Status process_gen20_query(PromisedQueryPtr &query);
  td::Status process_gen21_query(PromisedQueryPtr &query);
  td::Status process_gen22_query(PromisedQueryPtr &query);
  td::Status process_gen23_query(PromisedQueryPtr &query);
  td::Status process_gen24_query(PromisedQueryPtr &query);
  td::Status process_gen25_query(PromisedQueryPtr &query);
  td::Status process_gen26_query(PromisedQueryPtr &query);
  td::Status process_gen27_query(PromisedQueryPtr &query);
  td::Status process_gen28_query(PromisedQueryPtr &query);
  td::Status process_gen29_query(PromisedQueryPtr &query);
  td::Status process_gen30_query(PromisedQueryPtr &query);
  td::Status process_gen31_query(PromisedQueryPtr &query);
  td::Status process_gen32_query(PromisedQueryPtr &query);
  td::Status process_gen33_query(PromisedQueryPtr &query);
  td::Status process_gen34_query(PromisedQueryPtr &query);
  td::Status process_gen35_query(PromisedQueryPtr &query);
  td::Status process_gen36_query(PromisedQueryPtr &query);
  td::Status process_gen37_query(PromisedQueryPtr &query);
  td::Status process_gen38_query(PromisedQueryPtr &query);
  td::Status process_gen39_query(PromisedQueryPtr &query);
  td::Status process_gen40_query(PromisedQueryPtr &query);
  td::Status process_gen41_query(PromisedQueryPtr &query);
  td::Status process_gen42_query(PromisedQueryPtr &query);
  td::Status process_gen43_query(PromisedQueryPtr &query);
  td::Status process_gen44_query(PromisedQueryPtr &query);
  td::Status process_gen45_query(PromisedQueryPtr &query);
  td::Status process_gen46_query(PromisedQueryPtr &query);
  td::Status process_gen47_query(PromisedQueryPtr &query);
  td::Status process_gen48_query(PromisedQueryPtr &query);
  td::Status process_gen49_query(PromisedQueryPtr &query);
  td::Status process_gen50_query(PromisedQueryPtr &query);
  td::Status process_gen51_query(PromisedQueryPtr &query);
  td::Status process_gen52_query(PromisedQueryPtr &query);
  td::Status process_gen53_query(PromisedQueryPtr &query);
  td::Status process_gen54_query(PromisedQueryPtr &query);
  td::Status process_gen55_query(PromisedQueryPtr &query);
  td::Status process_gen56_query(PromisedQueryPtr &query);
  td::Status process_gen57_query(PromisedQueryPtr &query);
  td::Status process_gen58_query(PromisedQueryPtr &query);
  td::Status process_gen59_query(PromisedQueryPtr &query);
  td::Status process_gen60_query(PromisedQueryPtr &query);
  td::Status process_gen61_query(PromisedQueryPtr &query);
  td::Status process_gen62_query(PromisedQueryPtr &query);
  td::Status process_gen63_query(PromisedQueryPtr &query);
  td::Status process_gen64_query(PromisedQueryPtr &query);
  td::Status process_gen65_query(PromisedQueryPtr &query);
  td::Status process_gen66_query(PromisedQueryPtr &query);
  td::Status process_gen67_query(PromisedQueryPtr &query);
  td::Status process_gen68_query(PromisedQueryPtr &query);
  td::Status process_gen69_query(PromisedQueryPtr &query);
  td::Status process_gen70_query(PromisedQueryPtr &query);
  td::Status process_gen71_query(PromisedQueryPtr &query);
  td::Status process_gen72_query(PromisedQueryPtr &query);
  td::Status process_gen73_query(PromisedQueryPtr &query);
  td::Status process_gen74_query(PromisedQueryPtr &query);
  td::Status process_gen75_query(PromisedQueryPtr &query);
  td::Status process_gen76_query(PromisedQueryPtr &query);
  td::Status process_gen77_query(PromisedQueryPtr &query);
  td::Status process_gen78_query(PromisedQueryPtr &query);
  td::Status process_gen79_query(PromisedQueryPtr &query);
  class JsonGen0 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen0");
      object("id", id_);
      if (show_) {
        object("opt0", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen1 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen1");
      object("id", id_);
      if (show_) {
        object("opt1", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen2 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen2");
      object("id", id_);
      if (show_) {
        object("opt2", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen3 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen3");
      object("id", id_);
      if (show_) {
        object("opt3", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen4 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen4");
      object("id", id_);
      if (show_) {
        object("opt4", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen5 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen5");
      object("id", id_);
      if (show_) {
        object("opt5", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen6 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen6");
      object("id", id_);
      if (show_) {
        object("opt6", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen7 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen7");
      object("id", id_);
      if (show_) {
        object("opt7", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen8 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen8");
      object("id", id_);
      if (show_) {
        object("opt8", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen9 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen9");
      object("id", id_);
      if (show_) {
        object("opt9", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen10 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen10");
      object("id", id_);
      if (show_) {
        object("opt10", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen11 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen11");
      object("id", id_);
      if (show_) {
        object("opt11", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen12 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen12");
      object("id", id_);
      if (show_) {
        object("opt12", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen13 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen13");
      object("id", id_);
      if (show_) {
        object("opt13", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen14 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen14");
      object("id", id_);
      if (show_) {
        object("opt14", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen15 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen15");
      object("id", id_);
      if (show_) {
        object("opt15", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen16 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen16");
      object("id", id_);
      if (show_) {
        object("opt16", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen17 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen17");
      object("id", id_);
      if (show_) {
        object("opt17", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen18 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen18");
      object("id", id_);
      if (show_) {
        object("opt18", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen19 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen19");
      object("id", id_);
      if (show_) {
        object("opt19", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen20 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen20");
      object("id", id_);
      if (show_) {
        object("opt20", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen21 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen21");
      object("id", id_);
      if (show_) {
        object("opt21", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen22 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen22");
      object("id", id_);
      if (show_) {
        object("opt22", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen23 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen23");
      object("id", id_);
      if (show_) {
        object("opt23", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen24 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen24");
      object("id", id_);
      if (show_) {
        object("opt24", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen25 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen25");
      object("id", id_);
      if (show_) {
        object("opt25", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen26 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen26");
      object("id", id_);
      if (show_) {
        object("opt26", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen27 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen27");
      object("id", id_);
      if (show_) {
        object("opt27", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen28 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen28");
      object("id", id_);
      if (show_) {
        object("opt28", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen29 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen29");
      object("id", id_);
      if (show_) {
        object("opt29", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen30 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen30");
      object("id", id_);
      if (show_) {
        object("opt30", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen31 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen31");
      object("id", id_);
      if (show_) {
        object("opt31", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen32 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen32");
      object("id", id_);
      if (show_) {
        object("opt32", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen33 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen33");
      object("id", id_);
      if (show_) {
        object("opt33", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen34 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen34");
      object("id", id_);
      if (show_) {
        object("opt34", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen35 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen35");
      object("id", id_);
      if (show_) {
        object("opt35", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen36 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen36");
      object("id", id_);
      if (show_) {
        object("opt36", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen37 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen37");
      object("id", id_);
      if (show_) {
        object("opt37", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen38 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen38");
      object("id", id_);
      if (show_) {
        object("opt38", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen39 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen39");
      object("id", id_);
      if (show_) {
        object("opt39", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen40 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen40");
      object("id", id_);
      if (show_) {
        object("opt40", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen41 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen41");
      object("id", id_);
      if (show_) {
        object("opt41", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen42 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen42");
      object("id", id_);
      if (show_) {
        object("opt42", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen43 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen43");
      object("id", id_);
      if (show_) {
        object("opt43", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen44 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen44");
      object("id", id_);
      if (show_) {
        object("opt44", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen45 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen45");
      object("id", id_);
      if (show_) {
        object("opt45", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen46 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen46");
      object("id", id_);
      if (show_) {
        object("opt46", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen47 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen47");
      object("id", id_);
      if (show_) {
        object("opt47", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen48 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen48");
      object("id", id_);
      if (show_) {
        object("opt48", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen49 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen49");
      object("id", id_);
      if (show_) {
        object("opt49", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen50 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen50");
      object("id", id_);
      if (show_) {
        object("opt50", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen51 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen51");
      object("id", id_);
      if (show_) {
        object("opt51", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen52 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen52");
      object("id", id_);
      if (show_) {
        object("opt52", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen53 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen53");
      object("id", id_);
      if (show_) {
        object("opt53", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen54 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen54");
      object("id", id_);
      if (show_) {
        object("opt54", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen55 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen55");
      object("id", id_);
      if (show_) {
        object("opt55", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen56 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen56");
      object("id", id_);
      if (show_) {
        object("opt56", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen57 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen57");
      object("id", id_);
      if (show_) {
        object("opt57", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen58 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen58");
      object("id", id_);
      if (show_) {
        object("opt58", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen59 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen59");
      object("id", id_);
      if (show_) {
        object("opt59", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen60 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen60");
      object("id", id_);
      if (show_) {
        object("opt60", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen61 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen61");
      object("id", id_);
      if (show_) {
        object("opt61", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen62 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen62");
      object("id", id_);
      if (show_) {
        object("opt62", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen63 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen63");
      object("id", id_);
      if (show_) {
        object("opt63", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen64 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen64");
      object("id", id_);
      if (show_) {
        object("opt64", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen65 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen65");
      object("id", id_);
      if (show_) {
        object("opt65", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen66 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen66");
      object("id", id_);
      if (show_) {
        object("opt66", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen67 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen67");
      object("id", id_);
      if (show_) {
        object("opt67", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen68 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen68");
      object("id", id_);
      if (show_) {
        object("opt68", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen69 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen69");
      object("id", id_);
      if (show_) {
        object("opt69", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen70 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen70");
      object("id", id_);
      if (show_) {
        object("opt70", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen71 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen71");
      object("id", id_);
      if (show_) {
        object("opt71", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen72 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen72");
      object("id", id_);
      if (show_) {
        object("opt72", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen73 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen73");
      object("id", id_);
      if (show_) {
        object("opt73", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen74 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen74");
      object("id", id_);
      if (show_) {
        object("opt74", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen75 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen75");
      object("id", id_);
      if (show_) {
        object("opt75", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen76 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen76");
      object("id", id_);
      if (show_) {
        object("opt76", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen77 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen77");
      object("id", id_);
      if (show_) {
        object("opt77", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen78 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen78");
      object("id", id_);
      if (show_) {
        object("opt78", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
  class JsonGen79 {
   public:
    void store(td::JsonObjectScope *scope) const {
      auto object = *scope;
      object("type", "gen79");
      object("id", id_);
      if (show_) {
        object("opt79", id_);
      }
    }
    bool show_{false};
    int64_t id_{0};
  };
 private:
  std::map<std::string, td::Status (Client::*)(PromisedQueryPtr &)> methods_;
};
}  // namespace telegram_bot_api
