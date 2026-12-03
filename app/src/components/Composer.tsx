import { useEffect, useRef, useState } from "react";
import { Paperclip, SendHorizontal, Smile } from "lucide-react";

import { useT } from "../i18n";
import { useSendText } from "../store/StoreContext";
import { EmojiPicker } from "./EmojiPicker";

const MAX_CHARS = 8000;
const COUNTER_FROM = 7500;
const LINE_HEIGHT = 22;
const MAX_LINES = 6;

interface Props {
  lang: "en" | "es";
  onAttach: () => void;
}

export function Composer({ lang, onAttach }: Props) {
  const t = useT();
  const sendText = useSendText();
  const [text, setText] = useState("");
  const [pickerOpen, setPickerOpen] = useState(false);
  const areaRef = useRef<HTMLTextAreaElement>(null);
  const emojiBtnRef = useRef<HTMLButtonElement>(null);

  const trimmed = text.trim();
  const tooLong = text.length > MAX_CHARS;
  const canSend = trimmed.length > 0 && !tooLong;

  useEffect(() => {
    const el = areaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, LINE_HEIGHT * MAX_LINES + 20)}px`;
  }, [text]);

  const send = () => {
    if (!canSend) return;
    void sendText(trimmed);
    setText("");
    setPickerOpen(false);
    requestAnimationFrame(() => areaRef.current?.focus());
  };

  const insertEmoji = (emoji: string) => {
    const el = areaRef.current;
    if (!el) {
      setText((current) => current + emoji);
      return;
    }
    const start = el.selectionStart ?? text.length;
    const end = el.selectionEnd ?? start;
    const next = text.slice(0, start) + emoji + text.slice(end);
    if (next.length > MAX_CHARS) return;
    setText(next);
    requestAnimationFrame(() => {
      el.focus();
      const caret = start + emoji.length;
      el.setSelectionRange(caret, caret);
    });
  };

  return (
    <div className="composer">
      {pickerOpen ? (
        <EmojiPicker
          lang={lang}
          onPick={insertEmoji}
          onClose={() => {
            setPickerOpen(false);
            requestAnimationFrame(() => areaRef.current?.focus());
          }}
        />
      ) : null}

      <button
        ref={emojiBtnRef}
        type="button"
        className="icon-btn composer__emoji-btn"
        aria-label={t("composer.emoji")}
        title={t("composer.emoji")}
        aria-expanded={pickerOpen}
        onClick={() => setPickerOpen((open) => !open)}
      >
        <Smile size={20} aria-hidden="true" />
      </button>

      <button
        type="button"
        className="icon-btn"
        aria-label={t("composer.attach")}
        title={t("composer.attach")}
        onClick={onAttach}
      >
        <Paperclip size={20} aria-hidden="true" />
      </button>

      <div className="composer__field">
        <textarea
          ref={areaRef}
          className="composer__textarea"
          rows={1}
          placeholder={t("composer.placeholder")}
          aria-label={t("composer.placeholder")}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              send();
            }
          }}
        />
        {text.length > COUNTER_FROM ? (
          <span className={`composer__counter ${tooLong ? "composer__counter--over" : ""}`}>
            {text.length}/{MAX_CHARS}
          </span>
        ) : null}
      </div>

      <button
        type="button"
        className="composer__send"
        aria-label={t("composer.send")}
        title={t("composer.send")}
        disabled={!canSend}
        onClick={send}
      >
        <SendHorizontal size={20} aria-hidden="true" />
      </button>
    </div>
  );
}
