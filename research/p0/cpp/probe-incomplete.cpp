// SPDX-License-Identifier: MIT
struct Client {
  bool webhook_set_query = false;
  bool active_webhook_set_query = false;
  bool webhook_url_empty() const;
  int get_integer_arg(const char *, int, int, int);

  void process_get_updates_query() {
    if (!webhook_url_empty() || webhook_set_query || active_webhook_set_query) {
      return;
    }
    int limit = get_integer_arg("limit", 100, 1,
