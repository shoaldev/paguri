// Codicons (CC BY 4.0, © Microsoft), the files the app itself draws.
import account from '../../../crates/paguri_ui/assets/icons/account.svg?raw';
import add from '../../../crates/paguri_ui/assets/icons/add.svg?raw';
import console from '../../../crates/paguri_ui/assets/icons/link-external.svg?raw';
import check from '../../../crates/paguri_ui/assets/icons/check.svg?raw';
import copy from '../../../crates/paguri_ui/assets/icons/copy.svg?raw';
import filter from '../../../crates/paguri_ui/assets/icons/filter.svg?raw';
import globe from '../../../crates/paguri_ui/assets/icons/globe.svg?raw';
import list from '../../../crates/paguri_ui/assets/icons/list-flat.svg?raw';
import pin from '../../../crates/paguri_ui/assets/icons/pinned.svg?raw';
import play from '../../../crates/paguri_ui/assets/icons/play.svg?raw';
import search from '../../../crates/paguri_ui/assets/icons/search.svg?raw';
import settings from '../../../crates/paguri_ui/assets/icons/settings-gear.svg?raw';
import stop from '../../../crates/paguri_ui/assets/icons/debug-stop.svg?raw';
import sync from '../../../crates/paguri_ui/assets/icons/sync.svg?raw';
import tag from '../../../crates/paguri_ui/assets/icons/tag.svg?raw';

const icons = {
  account,
  add,
  console,
  check,
  copy,
  filter,
  globe,
  list,
  pin,
  play,
  search,
  settings,
  stop,
  sync,
  tag,
};

export type IconName = keyof typeof icons;

export function Icon({ name }: { name: IconName }) {
  return <span className="icon" aria-hidden dangerouslySetInnerHTML={{ __html: icons[name] }} />;
}
