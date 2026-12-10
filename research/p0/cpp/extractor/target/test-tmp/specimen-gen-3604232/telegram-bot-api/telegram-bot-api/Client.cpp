#include "Client.h"
namespace td {
Slice::Slice() = default;
Slice::Slice(const char *) {}
bool Slice::empty() const { return true; }
bool Slice::operator==(const char *) const { return false; }
std::string Slice::str() const { return {}; }
Slice::operator bool() const { return false; }
Status Status::Error(int, const char *) { return {}; }
Status Status::OK() { return {}; }
bool Status::is_error() const { return false; }
Status::operator bool() const { return true; }
}  // namespace td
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
    return td::Status::Error(400, "required");
  }
  return s_arg;
}
bool Client::to_bool(td::Slice value) { return value.str() == "true"; }
bool Client::init_methods() {
  methods_.emplace("gen0", &Client::process_gen0_query);
  methods_.emplace("gen1", &Client::process_gen1_query);
  methods_.emplace("gen2", &Client::process_gen2_query);
  methods_.emplace("gen3", &Client::process_gen3_query);
  methods_.emplace("gen4", &Client::process_gen4_query);
  methods_.emplace("gen5", &Client::process_gen5_query);
  methods_.emplace("gen6", &Client::process_gen6_query);
  methods_.emplace("gen7", &Client::process_gen7_query);
  methods_.emplace("gen8", &Client::process_gen8_query);
  methods_.emplace("gen9", &Client::process_gen9_query);
  methods_.emplace("gen10", &Client::process_gen10_query);
  methods_.emplace("gen11", &Client::process_gen11_query);
  methods_.emplace("gen12", &Client::process_gen12_query);
  methods_.emplace("gen13", &Client::process_gen13_query);
  methods_.emplace("gen14", &Client::process_gen14_query);
  methods_.emplace("gen15", &Client::process_gen15_query);
  methods_.emplace("gen16", &Client::process_gen16_query);
  methods_.emplace("gen17", &Client::process_gen17_query);
  methods_.emplace("gen18", &Client::process_gen18_query);
  methods_.emplace("gen19", &Client::process_gen19_query);
  methods_.emplace("gen20", &Client::process_gen20_query);
  methods_.emplace("gen21", &Client::process_gen21_query);
  methods_.emplace("gen22", &Client::process_gen22_query);
  methods_.emplace("gen23", &Client::process_gen23_query);
  methods_.emplace("gen24", &Client::process_gen24_query);
  methods_.emplace("gen25", &Client::process_gen25_query);
  methods_.emplace("gen26", &Client::process_gen26_query);
  methods_.emplace("gen27", &Client::process_gen27_query);
  methods_.emplace("gen28", &Client::process_gen28_query);
  methods_.emplace("gen29", &Client::process_gen29_query);
  methods_.emplace("gen30", &Client::process_gen30_query);
  methods_.emplace("gen31", &Client::process_gen31_query);
  methods_.emplace("gen32", &Client::process_gen32_query);
  methods_.emplace("gen33", &Client::process_gen33_query);
  methods_.emplace("gen34", &Client::process_gen34_query);
  methods_.emplace("gen35", &Client::process_gen35_query);
  methods_.emplace("gen36", &Client::process_gen36_query);
  methods_.emplace("gen37", &Client::process_gen37_query);
  methods_.emplace("gen38", &Client::process_gen38_query);
  methods_.emplace("gen39", &Client::process_gen39_query);
  methods_.emplace("gen40", &Client::process_gen40_query);
  methods_.emplace("gen41", &Client::process_gen41_query);
  methods_.emplace("gen42", &Client::process_gen42_query);
  methods_.emplace("gen43", &Client::process_gen43_query);
  methods_.emplace("gen44", &Client::process_gen44_query);
  methods_.emplace("gen45", &Client::process_gen45_query);
  methods_.emplace("gen46", &Client::process_gen46_query);
  methods_.emplace("gen47", &Client::process_gen47_query);
  methods_.emplace("gen48", &Client::process_gen48_query);
  methods_.emplace("gen49", &Client::process_gen49_query);
  methods_.emplace("gen50", &Client::process_gen50_query);
  methods_.emplace("gen51", &Client::process_gen51_query);
  methods_.emplace("gen52", &Client::process_gen52_query);
  methods_.emplace("gen53", &Client::process_gen53_query);
  methods_.emplace("gen54", &Client::process_gen54_query);
  methods_.emplace("gen55", &Client::process_gen55_query);
  methods_.emplace("gen56", &Client::process_gen56_query);
  methods_.emplace("gen57", &Client::process_gen57_query);
  methods_.emplace("gen58", &Client::process_gen58_query);
  methods_.emplace("gen59", &Client::process_gen59_query);
  methods_.emplace("gen60", &Client::process_gen60_query);
  methods_.emplace("gen61", &Client::process_gen61_query);
  methods_.emplace("gen62", &Client::process_gen62_query);
  methods_.emplace("gen63", &Client::process_gen63_query);
  methods_.emplace("gen64", &Client::process_gen64_query);
  methods_.emplace("gen65", &Client::process_gen65_query);
  methods_.emplace("gen66", &Client::process_gen66_query);
  methods_.emplace("gen67", &Client::process_gen67_query);
  methods_.emplace("gen68", &Client::process_gen68_query);
  methods_.emplace("gen69", &Client::process_gen69_query);
  methods_.emplace("gen70", &Client::process_gen70_query);
  methods_.emplace("gen71", &Client::process_gen71_query);
  methods_.emplace("gen72", &Client::process_gen72_query);
  methods_.emplace("gen73", &Client::process_gen73_query);
  methods_.emplace("gen74", &Client::process_gen74_query);
  methods_.emplace("gen75", &Client::process_gen75_query);
  methods_.emplace("gen76", &Client::process_gen76_query);
  methods_.emplace("gen77", &Client::process_gen77_query);
  methods_.emplace("gen78", &Client::process_gen78_query);
  methods_.emplace("gen79", &Client::process_gen79_query);
  return true;
}
td::Status Client::process_gen0_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType0>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen1_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond1")) {
    auto v = get_required_string_arg(query.get(), "arg1");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen2_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg2", 361, 11, 642);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen3_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg3");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen4_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType4>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen5_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg5", 277, 20, 290);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen6_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg6", 725, 35, 851);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen7_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond7")) {
    auto v = get_required_string_arg(query.get(), "arg7");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen8_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg8");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen9_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg9");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen10_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg10", 60, 18, 77);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen11_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg11", 123, 9, 579);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen12_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType12>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen13_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond13")) {
    auto v = get_required_string_arg(query.get(), "arg13");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen14_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond14")) {
    auto v = get_required_string_arg(query.get(), "arg14");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen15_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond15")) {
    auto v = get_required_string_arg(query.get(), "arg15");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen16_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg16");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen17_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType17>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen18_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg18", 275, 26, 389);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen19_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond19")) {
    auto v = get_required_string_arg(query.get(), "arg19");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen20_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType20>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen21_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType21>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen22_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg22");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen23_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg23");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen24_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType24>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen25_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg25");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen26_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg26", 500, 23, 752);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen27_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg27");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen28_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond28")) {
    auto v = get_required_string_arg(query.get(), "arg28");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen29_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond29")) {
    auto v = get_required_string_arg(query.get(), "arg29");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen30_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg30", 298, 31, 560);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen31_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg31", 66, 6, 373);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen32_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond32")) {
    auto v = get_required_string_arg(query.get(), "arg32");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen33_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg33");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen34_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg34");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen35_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType35>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen36_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg36", 209, -8, 513);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen37_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg37", 826, 8, 964);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen38_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg38", 751, 5, 899);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen39_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond39")) {
    auto v = get_required_string_arg(query.get(), "arg39");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen40_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond40")) {
    auto v = get_required_string_arg(query.get(), "arg40");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen41_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg41", 83, 17, 635);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen42_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg42", 419, 23, 535);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen43_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType43>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen44_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg44", 434, 11, 869);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen45_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg45", 354, -3, 485);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen46_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType46>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen47_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond47")) {
    auto v = get_required_string_arg(query.get(), "arg47");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen48_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg48");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen49_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg49");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen50_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType50>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen51_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg51");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen52_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg52");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen53_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg53", 5, 0, 192);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen54_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg54");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen55_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg55");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen56_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg56");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen57_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg57");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen58_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType58>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen59_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond59")) {
    auto v = get_required_string_arg(query.get(), "arg59");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen60_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond60")) {
    auto v = get_required_string_arg(query.get(), "arg60");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen61_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg61", 57, 39, 81);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen62_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType62>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen63_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg63", 584, 37, 697);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen64_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond64")) {
    auto v = get_required_string_arg(query.get(), "arg64");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen65_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg65");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen66_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType66>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen67_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType67>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen68_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg68");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen69_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond69")) {
    auto v = get_required_string_arg(query.get(), "arg69");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen70_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType70>();
  (void)o;
  return td::Status::OK();
}
td::Status Client::process_gen71_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg71");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen72_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond72")) {
    auto v = get_required_string_arg(query.get(), "arg72");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen73_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond73")) {
    auto v = get_required_string_arg(query.get(), "arg73");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen74_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg74");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen75_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg75");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen76_query(PromisedQueryPtr &query) {
  auto v = get_integer_arg(query.get(), "arg76", 107, 39, 915);
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen77_query(PromisedQueryPtr &query) {
  auto v = get_required_string_arg(query.get(), "arg77");
  (void)v;
  return td::Status::OK();
}
td::Status Client::process_gen78_query(PromisedQueryPtr &query) {
  if (query->has_arg("cond78")) {
    auto v = get_required_string_arg(query.get(), "arg78");
    (void)v;
  }
  return td::Status::OK();
}
td::Status Client::process_gen79_query(PromisedQueryPtr &query) {
  auto o = td::make_object<td::td_api::GenType79>();
  (void)o;
  return td::Status::OK();
}
}  // namespace telegram_bot_api
