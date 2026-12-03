// SPDX-License-Identifier: MIT
struct Client {
  void process_get_updates_query() {}
};

void call(Client *client) {
  client->process_get_updates_typo();
}
