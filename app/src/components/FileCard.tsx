import { convertFileSrc } from "@tauri-apps/api/core";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import {
  Download,
  File as FileIcon,
  FileArchive,
  FileCode,
  FileText,
  FolderOpen,
  Image as ImageIcon,
  Film,
  Music,
  X,
} from "lucide-react";

import { errorKey, useT } from "../i18n";
import { formatBytes, formatEta, formatName, formatSpeed } from "../lib/format";
import type { FileState } from "../store/reducer";
import type { ErrorCode } from "../types";
import { ProgressBar } from "./ProgressBar";

const IMAGE_EXT = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "avif"];
const VIDEO_EXT = ["mp4", "webm", "mov", "mkv", "avi"];
const AUDIO_EXT = ["mp3", "wav", "ogg", "flac", "m4a"];
const ARCHIVE_EXT = ["zip", "rar", "7z", "tar", "gz", "bz2", "xz"];
const TEXT_EXT = ["txt", "md", "pdf", "json", "log", "csv"];
const CODE_EXT = ["rs", "ts", "tsx", "js", "jsx", "py", "c", "cpp", "h", "go", "java", "sh", "css", "html"];

function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  if (dot <= 0 || dot === name.length - 1) return "";
  return name.slice(dot + 1).toLowerCase();
}

function iconFor(name: string) {
  const ext = extensionOf(name);
  if (IMAGE_EXT.includes(ext)) return ImageIcon;
  if (VIDEO_EXT.includes(ext)) return Film;
  if (AUDIO_EXT.includes(ext)) return Music;
  if (ARCHIVE_EXT.includes(ext)) return FileArchive;
  if (ext === "pdf") return FileText;
  if (TEXT_EXT.includes(ext)) return FileText;
  if (CODE_EXT.includes(ext)) return FileCode;
  return FileIcon;
}

export function isImageName(name: string): boolean {
  return IMAGE_EXT.includes(extensionOf(name));
}

interface Props {
  name: string;
  size: number;
  isOwn: boolean;
  /** Confirmed file state; `null` while our own share is still preparing. */
  state: FileState | null;
  preparing?: { hashed: number; total: number; failed: boolean; error: ErrorCode | null };
  onDownload?: () => void;
  onCancel?: (downloadId: number) => void;
  onRetry?: () => void;
}

export function FileCard({
  name,
  size,
  isOwn,
  state,
  preparing,
  onDownload,
  onCancel,
  onRetry,
}: Props) {
  const t = useT();
  const Icon = iconFor(name);
  const ext = extensionOf(name).toUpperCase();

  const open = (path: string) => {
    void openPath(path).catch(() => undefined);
  };
  const reveal = (path: string) => {
    void revealItemInDir(path).catch(() => undefined);
  };

  let thumbnail: string | null = null;
  if (!isOwn && state?.status === "done" && isImageName(name)) {
    thumbnail = convertFileSrc(state.path);
  }

  const pct = preparing && preparing.total > 0 ? preparing.hashed / preparing.total : 0;

  return (
    <div className="file-card">
      {thumbnail ? (
        <button
          type="button"
          className="file-card__thumb"
          onClick={() => state?.status === "done" && open(state.path)}
          aria-label={t("file.open")}
          title={t("file.open")}
        >
          <img src={thumbnail} alt={name} />
        </button>
      ) : null}

      <div className="file-card__row">
        <span className="file-card__icon" aria-hidden="true">
          <Icon size={22} />
        </span>
        <span className="file-card__meta">
          <span className="file-card__name" title={name}>
            {formatName(name)}
          </span>
          <span className="file-card__sub">
            {formatBytes(size)}
            {ext ? ` · ${ext}` : ""}
          </span>
        </span>
      </div>

      <div className="file-card__state">
        {preparing ? (
          preparing.failed ? (
            <span className="file-card__error">
              {t(errorKey(preparing.error ?? "Internal"))}
            </span>
          ) : (
            <div className="file-card__preparing">
              <ProgressBar value={pct} />
              <span className="file-card__note">
                {t("file.preparing", { pct: Math.round(pct * 100) })}
              </span>
            </div>
          )
        ) : state === null ? (
          <span className="file-card__note">{t("file.sharedByYou")}</span>
        ) : state.status === "gone" ? (
          <span className="file-card__note">{t("file.gone")}</span>
        ) : isOwn ? (
          <span className="file-card__note">{t("file.sharedByYou")}</span>
        ) : state.status === "available" ? (
          <button type="button" className="btn file-card__btn" onClick={onDownload}>
            <Download size={16} aria-hidden="true" />
            {t("file.download")}
          </button>
        ) : state.status === "downloading" ? (
          <div className="file-card__downloading">
            <ProgressBar value={state.total > 0 ? state.done / state.total : 0} />
            <div className="file-card__progress-row">
              <span className="file-card__note">
                {t("file.progress", {
                  done: formatBytes(state.done),
                  total: formatBytes(state.total),
                  speed: formatSpeed(state.bps),
                  eta: formatEta(
                    state.bps > 0 && state.total > state.done
                      ? (state.total - state.done) / state.bps
                      : null,
                  ),
                })}
              </span>
              <button
                type="button"
                className="icon-btn"
                aria-label={t("file.cancel")}
                title={t("file.cancel")}
                onClick={() => onCancel?.(state.downloadId)}
              >
                <X size={14} aria-hidden="true" />
              </button>
            </div>
          </div>
        ) : state.status === "done" ? (
          <div className="file-card__actions">
            <button type="button" className="btn file-card__btn" onClick={() => open(state.path)}>
              {t("file.open")}
            </button>
            <button
              type="button"
              className="btn file-card__btn"
              onClick={() => reveal(state.path)}
            >
              <FolderOpen size={16} aria-hidden="true" />
              {t("file.showInFolder")}
            </button>
          </div>
        ) : (
          <div className="file-card__failed">
            <span className="file-card__error">{t(errorKey(state.error))}</span>
            <button type="button" className="btn file-card__btn" onClick={onRetry}>
              {t("common.retry")}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
