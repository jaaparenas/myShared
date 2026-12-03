import { useEffect, useMemo, useRef, useState } from "react";
import {
  Clock,
  Coffee,
  Hash,
  Lightbulb,
  PawPrint,
  Plane,
  Search,
  Smile,
  Trophy,
  Users,
  X,
  type LucideIcon,
} from "lucide-react";

import { CATEGORY_LABEL_KEYS, CATEGORIES, EMOJI, searchEmoji, type Category } from "../data/emoji";
import { useT } from "../i18n";

// Session-only recents (never persisted), shared across mounts.
let recents: string[] = [];
const MAX_RECENTS = 24;

interface Props {
  lang: "en" | "es";
  onPick: (emoji: string) => void;
  onClose: () => void;
}

type Tab = "recent" | Category;

const CATEGORY_ICONS: Record<Category, LucideIcon> = {
  smileys: Smile,
  people: Users,
  animals: PawPrint,
  food: Coffee,
  activities: Trophy,
  travel: Plane,
  objects: Lightbulb,
  symbols: Hash,
};

const RECENT_ICON = Clock;

export function EmojiPicker({ lang, onPick, onClose }: Props) {
  const t = useT();
  const [query, setQuery] = useState("");
  const [tab, setTab] = useState<Tab>("smileys");
  const boxRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    const onDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (target && boxRef.current && !boxRef.current.contains(target)) {
        // Let the composer's emoji toggle handle its own click.
        const el = target instanceof Element ? target.closest(".composer__emoji-btn") : null;
        if (el) return;
        onClose();
      }
    };
    document.addEventListener("keydown", onKey);
    document.addEventListener("mousedown", onDown);
    return () => {
      document.removeEventListener("keydown", onKey);
      document.removeEventListener("mousedown", onDown);
    };
  }, [onClose]);

  const results = useMemo(() => searchEmoji(query, lang), [query, lang]);
  const recentEntries = useMemo(
    () => recents.map((emoji) => EMOJI.find((entry) => entry.e === emoji)).filter(Boolean),
    // Recompute whenever the picker opens a new session of picks.
    [tab, query],
  );

  const shown = query
    ? results
    : tab === "recent"
      ? (recentEntries as typeof EMOJI)
      : EMOJI.filter((entry) => entry.c === tab);

  const pick = (emoji: string, keepOpen: boolean) => {
    recents = [emoji, ...recents.filter((e) => e !== emoji)].slice(0, MAX_RECENTS);
    onPick(emoji);
    if (!keepOpen) onClose();
  };

  return (
    <div className="emoji-picker" ref={boxRef} role="dialog" aria-label={t("emoji.search")}>
      <div className="emoji-picker__top">
        <Search size={16} aria-hidden="true" className="muted" />
        <input
          className="emoji-picker__search"
          type="search"
          placeholder={t("emoji.search")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          autoFocus
        />
        <button
          type="button"
          className="icon-btn"
          aria-label={t("common.cancel")}
          title={t("common.cancel")}
          onClick={onClose}
        >
          <X size={16} aria-hidden="true" />
        </button>
      </div>

      {!query ? (
        <div className="emoji-picker__tabs" role="tablist" aria-label={t("emoji.search")}>
          {([
            ["recent", RECENT_ICON, t("emoji.recent")] as const,
            ...CATEGORIES.map(
              (category) =>
                [category, CATEGORY_ICONS[category], t(CATEGORY_LABEL_KEYS[category])] as const,
            ),
          ]).map(([value, Icon, label]) => (
            <button
              key={value}
              type="button"
              role="tab"
              aria-selected={tab === value}
              className={`emoji-picker__tab ${tab === value ? "is-active" : ""}`}
              onClick={() => setTab(value)}
              title={label}
              aria-label={label}
            >
              <Icon size={17} aria-hidden="true" />
            </button>
          ))}
        </div>
      ) : null}

      <div className="emoji-picker__grid" role="listbox" aria-label={t("emoji.search")}>
        {shown.map((entry) => (
          <button
            key={entry.e}
            type="button"
            role="option"
            aria-selected={false}
            aria-label={entry.e}
            title={entry.k.slice(0, 3).join(", ")}
            className="emoji-picker__cell"
            onClick={(e) => pick(entry.e, e.shiftKey)}
          >
            {entry.e}
          </button>
        ))}
        {shown.length === 0 ? <p className="muted emoji-picker__empty">…</p> : null}
      </div>
    </div>
  );
}
