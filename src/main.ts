import { invoke } from "@tauri-apps/api/core";
import idStrings from "../locales/id.json";
import enStrings from "../locales/en.json";
import "./styles.css";

type Lang = "id" | "en";

const strings: Record<Lang, Record<string, string>> = {
  id: idStrings as Record<string, string>,
  en: enStrings as Record<string, string>,
};

let lang: Lang = "id";
let step = 0;
let hw: any = null;
let existing: any = null;
let config: any = null;
let merged: any = null;
let backups: any[] = [];
let message = "";
let messageError = false;
let busy = false;

const answers: any = {
  screen: "sdr",
  audio_device: "headphones",
  subtitle_language: "eng,ind",
  audio_language: "",
  sub_font_size: null,
  priority: "quality",
  preset: "balanced",
  safe_mode: false,
  display_index: null,
  subtitle_file: null,
  make_default: false,
};

const app = document.getElementById("app")!;

function t(key: string): string {
  return strings[lang][key] ?? key;
}

function esc(value: unknown): string {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function element<T extends HTMLElement>(id: string): T | null {
  return document.getElementById(id) as T | null;
}

function formatBytes(size: number): string {
  if (!Number.isFinite(size) || size < 0) return "0 B";
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KB`;
  return `${(size / (1024 * 1024)).toFixed(1)} MB`;
}

async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    // Fallback for webviews without the async clipboard permission.
    const area = document.createElement("textarea");
    area.value = text;
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    document.execCommand("copy");
    document.body.removeChild(area);
  }
}

function topbar(): string {
  return `
    <div class="topbar">
      <div>
        <div class="brand">Framefolk</div>
        <div class="subbrand">${esc(t("app.description"))}</div>
        <div class="credit">${esc(t("app.developer"))}</div>
      </div>
      <div class="lang">
        <button data-lang="id" class="${lang === "id" ? "active" : ""}" ${busy ? "disabled" : ""}>ID</button>
        <button data-lang="en" class="${lang === "en" ? "active" : ""}" ${busy ? "disabled" : ""}>EN</button>
      </div>
    </div>`;
}

function steps(): string {
  return `<div class="steps">${[0, 1, 2, 3].map((i) => `<div class="step-dot ${i <= step ? "done" : ""}"></div>`).join("")}</div>`;
}

function messageBlock(): string {
  if (!message) return "";
  return `<div class="message ${messageError ? "error" : ""}">${esc(message)}</div>`;
}

function detectionSummary(): string {
  if (!hw) return "";
  const screen = hw.display?.hdr_capable ? "HDR" : "SDR";
  return `
    <div class="summary">
      <strong>${esc(t("detect.title"))}</strong><br />
      ${esc(t("detect.gpu"))}: ${esc(hw.gpu?.model)}<br />
      ${esc(t("detect.screen"))}: ${esc(hw.display?.width)}×${esc(hw.display?.height)}, ${screen}<br />
      ${esc(t("detect.panel"))}: ${esc(hw.display?.edid || "-")}<br />
      ${esc(t("detect.mpv"))}: ${esc(hw.mpv?.version)}
    </div>
    ${hw.confident ? "" : `<div class="note">${esc(t("error.detection"))}</div>`}`;
}

function displayOptions(): string {
  const displays: any[] = hw?.displays ?? [];
  if (displays.length <= 1) return "";
  const selected = answers.display_index ?? 0;
  return `
    <label class="field" for="display">${esc(t("wizard.display.title"))}</label>
    <select id="display">
      ${displays
        .map((d: any, index: number) => {
          const label = `${d.name || d.edid || `#${index + 1}`} — ${d.width}×${d.height} ${d.hdr_capable ? "HDR" : "SDR"}`;
          return `<option value="${index}" ${index === selected ? "selected" : ""}>${esc(label)}</option>`;
        })
        .join("")}
    </select>`;
}

function presetDescription(): string {
  return esc(t(`wizard.preset.${answers.preset}.desc`));
}

function existingSection(): string {
  if (!existing) return "";
  const hasAny = existing.exists && (existing.mpv_conf || existing.input_conf);
  const body = hasAny
    ? `<pre>${esc(existing.mpv_conf || "")}</pre><pre>${esc(existing.input_conf || "")}</pre>`
    : `<p class="hint">${esc(t("existing.empty"))}</p>`;
  return `
    <details class="existing">
      <summary>${esc(t("existing.title"))}</summary>
      <p class="hint">${esc(t("existing.note"))}</p>
      ${body}
    </details>`;
}

function stepWelcome(): string {
  return `
    ${topbar()}${steps()}
    <h1>Framefolk</h1>
    <p class="lead">${esc(t("wizard.welcome"))}</p>
    <div class="summary">${esc(t("app.tagline"))}</div>
    <div class="actions">
      <button id="start" class="primary" ${busy ? "disabled" : ""}>${esc(busy ? t("apply.working") : t("wizard.start"))}</button>
    </div>
    ${messageBlock()}`;
}

function stepQuestions(): string {
  return `
    ${topbar()}${steps()}
    <h1>${esc(t("wizard.questions.title"))}</h1>
    <p class="lead">${esc(t("wizard.questions.lead"))}</p>
    ${detectionSummary()}

    <label class="field" for="screen">${esc(t("wizard.screen.title"))}</label>
    <select id="screen">
      <option value="sdr" ${answers.screen === "sdr" ? "selected" : ""}>${esc(t("wizard.screen.sdr"))}</option>
      <option value="hdr" ${answers.screen === "hdr" ? "selected" : ""}>${esc(t("wizard.screen.hdr"))}</option>
      <option value="unknown" ${answers.screen === "unknown" ? "selected" : ""}>${esc(t("wizard.screen.unknown"))}</option>
    </select>
    ${displayOptions()}

    <label class="field" for="preset">${esc(t("wizard.preset.title"))}</label>
    <select id="preset">
      <option value="simple" ${answers.preset === "simple" ? "selected" : ""}>${esc(t("wizard.preset.simple"))}</option>
      <option value="balanced" ${answers.preset === "balanced" ? "selected" : ""}>${esc(t("wizard.preset.balanced"))}</option>
      <option value="quality" ${answers.preset === "quality" ? "selected" : ""}>${esc(t("wizard.preset.quality"))}</option>
    </select>
    <div class="hint" id="preset-desc">${presetDescription()}</div>

    <label class="field" for="audio">${esc(t("wizard.audio.title"))}</label>
    <select id="audio">
      <option value="laptop" ${answers.audio_device === "laptop" ? "selected" : ""}>${esc(t("wizard.audio.laptop"))}</option>
      <option value="headphones" ${answers.audio_device === "headphones" ? "selected" : ""}>${esc(t("wizard.audio.headphones"))}</option>
      <option value="home_theater" ${answers.audio_device === "home_theater" ? "selected" : ""}>${esc(t("wizard.audio.home_theater"))}</option>
    </select>

    <label class="field" for="langs">${esc(t("wizard.language.title"))}</label>
    <input id="langs" type="text" value="${esc(answers.subtitle_language)}" placeholder="eng,ind" />

    <label class="field" for="audio-lang">${esc(t("wizard.audio.language.title"))}</label>
    <input id="audio-lang" type="text" value="${esc(answers.audio_language ?? "")}" placeholder="eng" />

    <label class="field" for="sub-size">${esc(t("wizard.subtitle.size.title"))}</label>
    <input id="sub-size" type="number" min="0" max="200" value="${esc(answers.sub_font_size ?? "")}" placeholder="40" />

    <label class="field" for="priority">${esc(t("wizard.priority.title"))}</label>
    <select id="priority">
      <option value="quality" ${answers.priority === "quality" ? "selected" : ""}>${esc(t("wizard.priority.quality"))}</option>
      <option value="battery" ${answers.priority === "battery" ? "selected" : ""}>${esc(t("wizard.priority.battery"))}</option>
    </select>

    <label class="field" for="subfile">${esc(t("wizard.subtitle.title"))}</label>
    <input id="subfile" type="text" value="${esc(answers.subtitle_file ?? "")}" placeholder="C:/path/subtitle.ass" />

    <label class="check">
      <input id="safe" type="checkbox" ${answers.safe_mode ? "checked" : ""} />
      <span>
        <strong>${esc(t("wizard.safe.title"))}</strong>
        <span class="hint">${esc(t("wizard.safe.desc"))}</span>
      </span>
    </label>

    <label class="check">
      <input id="default" type="checkbox" ${answers.make_default ? "checked" : ""} />
      <span>${esc(t("wizard.default.title"))}</span>
    </label>

    ${existingSection()}

    <div class="actions">
      <button id="back" class="secondary" ${busy ? "disabled" : ""}>${esc(t("wizard.back"))}</button>
      <button id="next" class="primary" ${busy ? "disabled" : ""}>${esc(busy ? t("apply.working") : t("wizard.next"))}</button>
    </div>
    ${messageBlock()}`;
}

function previewBlock(title: string, text: string, copyKey: string): string {
  return `
    <div class="preview-block">
      <div class="preview-head">
        <strong>${esc(title)}</strong>
        <button class="secondary small" data-copy="${esc(copyKey)}" ${busy ? "disabled" : ""}>${esc(t("preview.copy"))}</button>
      </div>
      <pre>${esc(text)}</pre>
    </div>`;
}

function stepPreview(): string {
  const profiles = (config?.profiles ?? [])
    .map((p: any) => `<li>${esc(p.id)} — ${esc(Object.keys(p.options ?? {}).length)} ${esc(t("preview.options"))}</li>`)
    .join("");
  return `
    ${topbar()}${steps()}
    <h1>${esc(t("preview.title"))}</h1>
    <div class="summary">
      <strong>${esc(t("preview.profiles"))}</strong>
      <ul>${profiles}</ul>
    </div>
    ${previewBlock(t("preview.mpv"), merged?.mpv_conf ?? config?.mpv_conf ?? "", "mpv")}
    ${previewBlock(t("preview.input"), merged?.input_conf ?? config?.input_conf ?? "", "input")}
    <div class="actions">
      <button id="back" class="secondary" ${busy ? "disabled" : ""}>${esc(t("wizard.back"))}</button>
      <button id="download" class="secondary" ${busy ? "disabled" : ""}>${esc(t("preview.download"))}</button>
      <button id="apply" class="primary" ${busy ? "disabled" : ""}>${esc(busy ? t("apply.working") : t("apply.button"))}</button>
    </div>
    ${messageBlock()}`;
}

function backupList(): string {
  if (!backups.length) return `<p class="hint">${esc(t("backup.none"))}</p>`;
  return `
    <ul class="backups">
      ${backups
        .map(
          (b: any) => `
        <li>
          <span>${esc(t(`backup.kind.${b.kind}`))} · ${esc(b.timestamp)} · ${esc(formatBytes(Number(b.size)))}</span>
          <button class="secondary small" data-restore="${esc(b.file)}" ${busy ? "disabled" : ""}>${esc(t("backup.restore"))}</button>
        </li>`,
        )
        .join("")}
    </ul>`;
}

function stepDone(): string {
  return `
    ${topbar()}${steps()}
    <h1>${esc(t("apply.success"))}</h1>
    <p class="lead">${esc(t("apply.success.lead"))}</p>
    <div class="summary">
      <strong>${esc(t("backup.title"))}</strong>
      ${backupList()}
    </div>
    <div class="actions">
      <button id="restore" class="secondary" ${busy ? "disabled" : ""}>${esc(t("backup.rollback"))}</button>
      <button id="diagnostics" class="secondary" ${busy ? "disabled" : ""}>${esc(t("diagnostics.button"))}</button>
    </div>
    ${messageBlock()}`;
}

function syncAnswersFromForm(): void {
  const screen = element<HTMLSelectElement>("screen");
  if (screen) answers.screen = screen.value;
  const display = element<HTMLSelectElement>("display");
  if (display) answers.display_index = Number(display.value);
  const preset = element<HTMLSelectElement>("preset");
  if (preset) answers.preset = preset.value;
  const audio = element<HTMLSelectElement>("audio");
  if (audio) answers.audio_device = audio.value;
  const langs = element<HTMLInputElement>("langs");
  if (langs) answers.subtitle_language = langs.value;
  const audioLang = element<HTMLInputElement>("audio-lang");
  if (audioLang) answers.audio_language = audioLang.value.trim();
  const subSize = element<HTMLInputElement>("sub-size");
  if (subSize) {
    const value = Number(subSize.value);
    answers.sub_font_size = subSize.value && Number.isFinite(value) ? Math.round(value) : null;
  }
  const priority = element<HTMLSelectElement>("priority");
  if (priority) answers.priority = priority.value;
  const subfile = element<HTMLInputElement>("subfile");
  if (subfile) answers.subtitle_file = subfile.value.trim() || null;
  const safe = element<HTMLInputElement>("safe");
  if (safe) answers.safe_mode = safe.checked;
  const makeDefault = element<HTMLInputElement>("default");
  if (makeDefault) answers.make_default = makeDefault.checked;
}

function presetFromAnswers(): void {
  const preset = element<HTMLSelectElement>("preset");
  if (preset) answers.preset = preset.value;
  const desc = element<HTMLDivElement>("preset-desc");
  if (desc) desc.textContent = t(`wizard.preset.${answers.preset}.desc`);
}

async function loadBackups(): Promise<void> {
  try {
    backups = await invoke("list_backups");
  } catch (e) {
    message = String(e);
    messageError = true;
  }
}

function render(): void {
  const views = [stepWelcome, stepQuestions, stepPreview, stepDone];
  app.innerHTML = `<div class="card">${views[step]()}</div>`;

  app.querySelectorAll<HTMLButtonElement>("[data-lang]").forEach((b) => {
    b.onclick = () => {
      syncAnswersFromForm();
      lang = b.dataset.lang as Lang;
      render();
    };
  });

  const preset = element<HTMLSelectElement>("preset");
  if (preset) preset.onchange = presetFromAnswers;

  const start = element<HTMLButtonElement>("start");
  if (start)
    start.onclick = async () => {
      busy = true;
      render();
      try {
        const [detected, current] = await Promise.all([
          invoke("detect_hardware"),
          invoke("read_existing_config"),
        ]);
        hw = detected;
        existing = current;
        const displays: any[] = hw?.displays ?? [];
        if (displays.length > 1) {
          const primary = displays.findIndex((d: any) => d.primary === true);
          answers.display_index = primary >= 0 ? primary : 0;
        } else {
          answers.display_index = null;
        }
        message = "";
        messageError = false;
        step = 1;
      } catch (e) {
        message = String(e);
        messageError = true;
      }
      busy = false;
      render();
    };

  const back = element<HTMLButtonElement>("back");
  if (back)
    back.onclick = () => {
      syncAnswersFromForm();
      step -= 1;
      message = "";
      render();
    };

  const next = element<HTMLButtonElement>("next");
  if (next)
    next.onclick = async () => {
      syncAnswersFromForm();
      busy = true;
      render();
      try {
        config = await invoke("preview_config", { answers });
        merged = await invoke("preview_merged", { config });
        message = "";
        messageError = false;
        step = 2;
      } catch (e) {
        message = String(e);
        messageError = true;
      }
      busy = false;
      render();
    };

  app.querySelectorAll<HTMLButtonElement>("[data-copy]").forEach((b) => {
    b.onclick = async () => {
      const which = b.dataset.copy;
      const text = which === "input" ? (merged?.input_conf ?? config?.input_conf ?? "") : (merged?.mpv_conf ?? config?.mpv_conf ?? "");
      await copyText(text);
      message = t("preview.copied");
      messageError = false;
      render();
    };
  });

  const download = element<HTMLButtonElement>("download");
  if (download)
    download.onclick = async () => {
      busy = true;
      render();
      try {
        const paths: unknown = await invoke("save_preview", { config });
        const text = Array.isArray(paths) ? paths.join("\n") : String(paths);
        message = `${t("preview.download.done")} ${text}`;
        messageError = false;
      } catch (e) {
        message = String(e);
        messageError = true;
      }
      busy = false;
      render();
    };

  const apply = element<HTMLButtonElement>("apply");
  if (apply)
    apply.onclick = async () => {
      busy = true;
      render();
      try {
        const report: any = await invoke("apply_config", { config });
        message = (report.messages ?? []).join("\n");
        messageError = !report.ok;
        if (report.ok) {
          step = 3;
          await loadBackups();
        }
      } catch (e) {
        message = String(e);
        messageError = true;
      }
      busy = false;
      render();
    };

  const restore = element<HTMLButtonElement>("restore");
  if (restore)
    restore.onclick = async () => {
      busy = true;
      render();
      try {
        const lines: string[] = await invoke("rollback");
        message = lines.join("\n") || t("restore.none");
        messageError = false;
        await loadBackups();
      } catch (e) {
        message = String(e);
        messageError = true;
      }
      busy = false;
      render();
    };

  app.querySelectorAll<HTMLButtonElement>("[data-restore]").forEach((b) => {
    b.onclick = async () => {
      busy = true;
      render();
      try {
        await invoke("restore_backup", { file: b.dataset.restore });
        message = t("restore.restored");
        messageError = false;
        await loadBackups();
      } catch (e) {
        message = String(e);
        messageError = true;
      }
      busy = false;
      render();
    };
  });

  const diagnostics = element<HTMLButtonElement>("diagnostics");
  if (diagnostics)
    diagnostics.onclick = async () => {
      busy = true;
      render();
      try {
        const path: string = await invoke("export_diagnostics");
        message = `${t("diagnostics.saved")} ${path}`;
        messageError = false;
      } catch (e) {
        message = String(e);
        messageError = true;
      }
      busy = false;
      render();
    };
}

render();
