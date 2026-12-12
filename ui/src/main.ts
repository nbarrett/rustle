import "../styles.css";
import {
  checkForAppUpdate,
  downloadAndInstallAppUpdate,
  downloadModel,
  getAppVersion,
  getConfig,
  getDictationEnabled,
  getDictationHistory,
  getLastTranscript,
  hostPlatform,
  installIntoApplications,
  listHotkeyChoices,
  listMicrophones,
  listModels,
  listenForDictationStatus,
  listenForMacosSetup,
  listenForPhoneDictate,
  listenForModelDownloadProgress,
  macosSetupStatus,
  notifyHotkeyEdge,
  openPermissionSettings,
  requestDictationPermissions,
  readUtf8Path,
  relaunchApp,
  saveAndApplyConfig,
  saveDictationHistory,
  saveLastTranscriptText,
  setDictationEnabled,
  writeUtf8Path,
} from "./commands";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { Update } from "@tauri-apps/plugin-updater";
import type {
  Config,
  Correction,
  DictationStatusEvent,
  HistoryEntry,
  HotkeyChoice,
  HotkeyOption,
  MacosSetupStatus,
  ModelChoice,
  PermissionPane,
} from "./types";

let hotkeyChoices: HotkeyOption[] = [
  { value: "Function", label: "🌐 Globe (fn)" },
  { value: "RightOption", label: "Right Option" },
  { value: "RightControl", label: "Right Control" },
  { value: "F8", label: "F8" },
  { value: "F9", label: "F9" },
];

function hostOsFromUserAgent(): string {
  const ua = navigator.userAgent;
  if (/Windows/i.test(ua)) return "windows";
  if (/Linux/i.test(ua) && !/Android/i.test(ua)) return "linux";
  return "macos";
}

let platformName = hostOsFromUserAgent();
document.documentElement.dataset.os = platformName;

const HISTORY_STORAGE_KEY = "rustle-history";
const LAST_TRANSCRIPT_STORAGE_KEY = "rustle-last-transcript";
const HISTORY_LIMIT = 200;
const DEFAULT_MODEL_FILE_NAME = "ggml-base.en.bin";

function requiredElement<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) {
    throw new Error(`missing #${id}`);
  }
  return element as T;
}

const elements = {
  statusPill: requiredElement<HTMLSpanElement>("status-pill"),
  dictationToggle: requiredElement<HTMLInputElement>("dictation-toggle"),
  dictationCaption: requiredElement<HTMLSpanElement>("dictation-caption"),
  hotkeySelect: requiredElement<HTMLSelectElement>("hotkey-select"),
  hotkeyHint: requiredElement<HTMLParagraphElement>("hotkey-hint"),
  microphoneSelect: requiredElement<HTMLSelectElement>("microphone-select"),
  modelSelect: requiredElement<HTMLSelectElement>("model-select"),
  modelDownload: requiredElement<HTMLButtonElement>("model-download"),
  downloadStatus: requiredElement<HTMLParagraphElement>("download-status"),
  enterToggle: requiredElement<HTMLInputElement>("enter-toggle"),
  enterCaption: requiredElement<HTMLSpanElement>("enter-caption"),
  silenceAudioToggle: requiredElement<HTMLInputElement>("silence-audio-toggle"),
  launchToggle: requiredElement<HTMLInputElement>("launch-toggle"),
  holdPad: requiredElement<HTMLDivElement>("hold-pad"),
  holdToTalk: requiredElement<HTMLButtonElement>("hold-to-talk"),
  holdMicCaption: requiredElement<HTMLParagraphElement>("hold-mic-caption"),
  setupStuckHint: requiredElement<HTMLParagraphElement>("setup-stuck-hint"),
  copyTranscript: requiredElement<HTMLButtonElement>("copy-transcript"),
  liveTranscript: requiredElement<HTMLTextAreaElement>("live-transcript"),
  historyList: requiredElement<HTMLDivElement>("history-list"),
  clearHistory: requiredElement<HTMLButtonElement>("clear-history"),
  correctionsList: requiredElement<HTMLDivElement>("corrections-list"),
  correctionsSearch: requiredElement<HTMLInputElement>("corrections-search"),
  addCorrection: requiredElement<HTMLButtonElement>("add-correction"),
  clearCorrections: requiredElement<HTMLButtonElement>("clear-corrections"),
  exportCorrections: requiredElement<HTMLButtonElement>("export-corrections"),
  importCorrections: requiredElement<HTMLButtonElement>("import-corrections"),
  correctionsFileNote: requiredElement<HTMLParagraphElement>("corrections-file-note"),
  exportHistory: requiredElement<HTMLButtonElement>("export-history"),
  importHistory: requiredElement<HTMLButtonElement>("import-history"),
  historyFileNote: requiredElement<HTMLParagraphElement>("history-file-note"),
  appVersion: requiredElement<HTMLSpanElement>("app-version"),
  saveButton: requiredElement<HTMLButtonElement>("save-button"),
  saveNote: requiredElement<HTMLSpanElement>("save-note"),
  insertBanner: requiredElement<HTMLDivElement>("insert-banner"),
  insertNote: requiredElement<HTMLParagraphElement>("insert-note"),
  openAccessibility: requiredElement<HTMLButtonElement>("open-accessibility"),
  setupBanner: requiredElement<HTMLDivElement>("setup-banner"),
  setupNote: requiredElement<HTMLParagraphElement>("setup-note"),
  setupList: requiredElement<HTMLUListElement>("setup-list"),
  setupPermissions: requiredElement<HTMLButtonElement>("setup-permissions"),
  setupInstall: requiredElement<HTMLButtonElement>("setup-install"),
  updateBanner: requiredElement<HTMLDivElement>("update-banner"),
  updateNote: requiredElement<HTMLParagraphElement>("update-note"),
  installUpdate: requiredElement<HTMLButtonElement>("install-update"),
  checkUpdates: requiredElement<HTMLButtonElement>("check-updates"),
  wordReplace: requiredElement<HTMLDivElement>("word-replace"),
  wordReplaceFrom: requiredElement<HTMLSpanElement>("word-replace-from"),
  wordReplaceTo: requiredElement<HTMLInputElement>("word-replace-to"),
  wordReplaceCancel: requiredElement<HTMLButtonElement>("word-replace-cancel"),
  wordReplaceSave: requiredElement<HTMLButtonElement>("word-replace-save"),
};

let dictationHistory: HistoryEntry[] = [];
let historyRangeAnchor: { entryIndex: number; wordIndex: number } | null = null;
let selectedModelFileName = DEFAULT_MODEL_FILE_NAME;
let corrections: Correction[] = [];
let modelCatalog: ModelChoice[] = [];
let wordReplaceEntryIndex: number | null = null;
let wordReplaceSpoken = "";
let pendingUpdate: Update | null = null;
let insertBannerPane: PermissionPane = "accessibility";

function isHistoryEntry(value: unknown): value is HistoryEntry {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const entry = value as { text?: unknown; time?: unknown };
  return typeof entry.text === "string" && typeof entry.time === "string";
}

function historyFromLocalStorage(): HistoryEntry[] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(HISTORY_STORAGE_KEY) || "[]");
    if (!Array.isArray(parsed)) {
      return [];
    }
    return parsed.filter(isHistoryEntry).slice(0, HISTORY_LIMIT);
  } catch {
    return [];
  }
}

function saveHistory(): void {
  const entries = dictationHistory.slice(0, HISTORY_LIMIT);
  try {
    localStorage.setItem(HISTORY_STORAGE_KEY, JSON.stringify(entries));
  } catch {
    return;
  }
  void saveDictationHistory(entries);
}

async function loadHistory(): Promise<HistoryEntry[]> {
  try {
    const fromDisk = (await getDictationHistory()).filter(isHistoryEntry);
    if (fromDisk.length > 0) {
      return fromDisk.slice(0, HISTORY_LIMIT);
    }
  } catch {
    return historyFromLocalStorage();
  }
  return historyFromLocalStorage();
}

function renderHistory(): void {
  historyRangeAnchor = null;
  elements.historyList.replaceChildren();
  dictationHistory.forEach((entry, entryIndex) => {
    const item = document.createElement("div");
    item.className = "history-item";
    const time = document.createElement("span");
    time.className = "history-time";
    time.textContent = entry.time;
    const text = document.createElement("span");
    text.className = "history-text";
    appendHistoryWords(text, entry.text, entryIndex);
    text.addEventListener("mouseup", () => {
      const spoken = selectedPhraseInside(text);
      if (spoken === null || !spoken.includes(" ")) {
        return;
      }
      historyRangeAnchor = null;
      openWordReplacement(entryIndex, spoken);
    });
    item.append(time, text);
    elements.historyList.appendChild(item);
  });
}

function selectedPhraseInside(container: HTMLElement): string | null {
  const selection = window.getSelection();
  if (!selection || selection.isCollapsed || selection.rangeCount === 0) {
    return null;
  }
  const range = selection.getRangeAt(0);
  if (!container.contains(range.commonAncestorContainer)) {
    return null;
  }
  const spoken = selection.toString().replace(/\s+/g, " ").trim();
  if (spoken === "") {
    return null;
  }
  return spoken;
}

type HistoryToken =
  | { kind: "word"; text: string; wordIndex: number }
  | { kind: "gap"; text: string };

function historyTokensFromText(text: string): HistoryToken[] {
  const parts = text.split(/([A-Za-z0-9]+(?:['’][A-Za-z0-9]+)*)/);
  const tokens: HistoryToken[] = [];
  let wordIndex = 0;
  for (const part of parts) {
    if (part === "") {
      continue;
    }
    if (/^[A-Za-z0-9]/.test(part)) {
      tokens.push({ kind: "word", text: part, wordIndex });
      wordIndex += 1;
    } else {
      tokens.push({ kind: "gap", text: part });
    }
  }
  return tokens;
}

function spokenPhraseBetweenWords(
  tokens: HistoryToken[],
  startWord: number,
  endWord: number,
): string {
  const from = Math.min(startWord, endWord);
  const to = Math.max(startWord, endWord);
  let collecting = false;
  let phrase = "";
  for (const token of tokens) {
    if (token.kind === "word") {
      if (token.wordIndex === from) {
        collecting = true;
      }
      if (collecting) {
        phrase += token.text;
      }
      if (token.wordIndex === to) {
        break;
      }
    } else if (collecting) {
      phrase += token.text;
    }
  }
  return phrase.replace(/\s+/g, " ").trim();
}

function paintHistoryWordRange(
  container: HTMLElement,
  startWord: number,
  endWord: number,
): void {
  const from = Math.min(startWord, endWord);
  const to = Math.max(startWord, endWord);
  container.querySelectorAll(".history-word").forEach((node) => {
    const word = node as HTMLElement;
    const index = Number(word.dataset.wordIndex);
    word.classList.toggle("is-in-range", index >= from && index <= to);
  });
}

function clearHistoryWordRange(container: HTMLElement | Document = document): void {
  container.querySelectorAll(".history-word.is-in-range").forEach((node) => {
    node.classList.remove("is-in-range");
  });
}

function appendHistoryWords(
  container: HTMLElement,
  text: string,
  entryIndex: number,
): void {
  const tokens = historyTokensFromText(text);
  for (const token of tokens) {
    if (token.kind === "gap") {
      container.append(token.text);
      continue;
    }
    const word = document.createElement("span");
    word.className = "history-word";
    word.dataset.wordIndex = String(token.wordIndex);
    word.textContent = token.text;
    word.addEventListener("click", (event) => {
      event.preventDefault();
      event.stopPropagation();
      if (
        historyRangeAnchor !== null &&
        historyRangeAnchor.entryIndex === entryIndex
      ) {
        const spoken = spokenPhraseBetweenWords(
          tokens,
          historyRangeAnchor.wordIndex,
          token.wordIndex,
        );
        historyRangeAnchor = null;
        clearHistoryWordRange();
        if (spoken !== "") {
          openWordReplacement(entryIndex, spoken);
        }
        return;
      }
      historyRangeAnchor = { entryIndex, wordIndex: token.wordIndex };
      clearHistoryWordRange();
      paintHistoryWordRange(container, token.wordIndex, token.wordIndex);
    });
    word.addEventListener("mouseenter", () => {
      if (
        historyRangeAnchor === null ||
        historyRangeAnchor.entryIndex !== entryIndex
      ) {
        return;
      }
      paintHistoryWordRange(container, historyRangeAnchor.wordIndex, token.wordIndex);
    });
    container.append(word);
  }
}

function keepLettersAsTyped(field: HTMLInputElement): void {
  field.autocapitalize = "none";
  field.autocomplete = "off";
  field.spellcheck = false;
  field.setAttribute("autocorrect", "off");
  let lastTypedKey = "";
  field.addEventListener("keydown", (event) => {
    lastTypedKey =
      event.key.length === 1 && !event.metaKey && !event.ctrlKey && !event.altKey
        ? event.key
        : "";
  });
  field.addEventListener("beforeinput", (event) => {
    if (event.inputType !== "insertText" || event.data === null) {
      return;
    }
    const typed = lastTypedKey;
    if (typed.length !== 1 || event.data === typed) {
      return;
    }
    if (event.data.toLocaleLowerCase() !== typed.toLocaleLowerCase()) {
      return;
    }
    event.preventDefault();
    const start = field.selectionStart ?? field.value.length;
    const end = field.selectionEnd ?? start;
    field.value = field.value.slice(0, start) + typed + field.value.slice(end);
    const caret = start + typed.length;
    field.setSelectionRange(caret, caret);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

function openWordReplacement(entryIndex: number, spoken: string): void {
  window.getSelection()?.removeAllRanges();
  wordReplaceEntryIndex = entryIndex;
  wordReplaceSpoken = spoken;
  elements.wordReplaceFrom.textContent = spoken;
  const existing = corrections.find(
    (rule) => rule.spoken.toLocaleLowerCase() === spoken.toLocaleLowerCase(),
  );
  elements.wordReplaceTo.value = existing?.written ?? "";
  elements.wordReplace.hidden = false;
  elements.wordReplaceTo.focus();
  elements.wordReplaceTo.select();
}

function closeWordReplacement(): void {
  wordReplaceEntryIndex = null;
  wordReplaceSpoken = "";
  historyRangeAnchor = null;
  clearHistoryWordRange();
  elements.wordReplace.hidden = true;
  elements.wordReplaceTo.value = "";
}

function replaceWordInText(text: string, spoken: string, written: string): string {
  if (spoken === "") {
    return text;
  }
  const lowerText = text.toLocaleLowerCase();
  const lowerSpoken = spoken.toLocaleLowerCase();
  let result = "";
  let index = 0;
  while (index < text.length) {
    const found = lowerText.indexOf(lowerSpoken, index);
    if (found === -1) {
      result += text.slice(index);
      break;
    }
    const end = found + spoken.length;
    const preceded = found > 0 && isCorrectionWordCharacter(text.charAt(found - 1));
    const followed = end < text.length && isCorrectionWordCharacter(text.charAt(end));
    result += text.slice(index, found);
    result += preceded || followed ? text.slice(found, end) : written;
    index = end;
  }
  return result;
}

function isCorrectionWordCharacter(character: string): boolean {
  return /[A-Za-z0-9]/.test(character);
}

async function persistCorrections(): Promise<void> {
  const config = await getConfig();
  await saveAndApplyConfig(
    {
      ...config,
      corrections: corrections
        .map((rule) => ({ spoken: rule.spoken.trim(), written: rule.written.trim() }))
        .filter((rule) => rule.spoken !== ""),
    },
    false,
  );
}

async function saveWordReplacement(): Promise<void> {
  const written = elements.wordReplaceTo.value.trim();
  const spoken = wordReplaceSpoken.trim();
  const entryIndex = wordReplaceEntryIndex;
  if (spoken === "" || written === "" || entryIndex === null) {
    return;
  }
  const existing = corrections.find(
    (rule) => rule.spoken.toLocaleLowerCase() === spoken.toLocaleLowerCase(),
  );
  if (existing) {
    existing.written = written;
  } else {
    corrections.push({ spoken, written });
  }
  const entry = dictationHistory[entryIndex];
  if (entry) {
    entry.text = replaceWordInText(entry.text, spoken, written);
    saveHistory();
  }
  renderCorrections();
  renderHistory();
  closeWordReplacement();
  try {
    await persistCorrections();
  } catch {
    return;
  }

}

function persistLastTranscript(text: string): void {
  try {
    localStorage.setItem(LAST_TRANSCRIPT_STORAGE_KEY, text);
  } catch {
    return;
  }
  void saveLastTranscriptText(text);
}

function showLastTranscript(text: string, persist: boolean): void {
  elements.liveTranscript.value = text;
  elements.liveTranscript.scrollTop = elements.liveTranscript.scrollHeight;
  if (persist) {
    persistLastTranscript(text);
  }
}

async function loadLastTranscript(): Promise<string> {
  try {
    const fromDisk = await getLastTranscript();
    if (fromDisk !== "") {
      return fromDisk;
    }
  } catch {
    return localStorage.getItem(LAST_TRANSCRIPT_STORAGE_KEY) ?? "";
  }
  return localStorage.getItem(LAST_TRANSCRIPT_STORAGE_KEY) ?? "";
}

function addHistoryEntry(text: string | undefined): void {
  const trimmed = (text ?? "").trim();
  if (!trimmed) {
    return;
  }
  const stamp = new Date().toLocaleString([], {
    day: "numeric",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
  dictationHistory.unshift({ text: trimmed, time: stamp });
  dictationHistory = dictationHistory.slice(0, HISTORY_LIMIT);
  saveHistory();
  renderHistory();
  showLastTranscript(trimmed, true);

}

function trimmedCorrections(): Correction[] {
  return corrections
    .map((rule) => ({ spoken: rule.spoken.trim(), written: rule.written.trim() }))
    .filter((rule) => rule.spoken !== "");
}

function isCorrectionRecord(value: unknown): value is Correction {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const record = value as { spoken?: unknown; written?: unknown };
  return typeof record.spoken === "string" && typeof record.written === "string";
}

function correctionsFromUnknown(value: unknown): Correction[] {
  if (Array.isArray(value)) {
    return value.filter(isCorrectionRecord).map((rule) => ({
      spoken: rule.spoken.trim(),
      written: rule.written.trim(),
    }));
  }
  if (typeof value === "object" && value !== null) {
    const record = value as { corrections?: unknown };
    if (Array.isArray(record.corrections)) {
      return correctionsFromUnknown(record.corrections);
    }
    return [];
  }
  throw new Error("file is not a list of word corrections");
}

function historyFromUnknown(value: unknown): HistoryEntry[] {
  if (typeof value !== "object" || value === null) {
    return [];
  }
  const record = value as { history?: unknown };
  if (!Array.isArray(record.history)) {
    return [];
  }
  return record.history.filter(isHistoryEntry).map((entry) => ({
    text: entry.text.trim(),
    time: entry.time,
  }));
}

function mergeImportedCorrections(incoming: Correction[]): number {
  let added = 0;
  for (const rule of incoming) {
    if (rule.spoken === "") {
      continue;
    }
    const existing = corrections.find(
      (current) => current.spoken.toLocaleLowerCase() === rule.spoken.toLocaleLowerCase(),
    );
    if (existing) {
      existing.written = rule.written;
    } else {
      corrections.push({ spoken: rule.spoken, written: rule.written });
      added += 1;
    }
  }
  return added;
}

function mergeImportedHistory(incoming: HistoryEntry[]): number {
  const seen = new Set(
    dictationHistory.map((entry) => `${entry.time}\0${entry.text}`),
  );
  const extra: HistoryEntry[] = [];
  for (const entry of incoming) {
    if (entry.text === "") {
      continue;
    }
    const key = `${entry.time}\0${entry.text}`;
    if (seen.has(key)) {
      continue;
    }
    seen.add(key);
    extra.push({ text: entry.text, time: entry.time });
  }
  dictationHistory = [...dictationHistory, ...extra].slice(0, HISTORY_LIMIT);
  saveHistory();
  return extra.length;
}

function setWordsFileNote(text: string): void {
  elements.correctionsFileNote.textContent = text;
  elements.historyFileNote.textContent = text;
}

function importedWordsSummary(correctionsAdded: number, historyAdded: number): string {
  const correctionBit =
    correctionsAdded === 1 ? "1 correction" : `${correctionsAdded} corrections`;
  const historyBit =
    historyAdded === 1 ? "1 history entry" : `${historyAdded} history entries`;
  return `Imported ${correctionBit} and ${historyBit}.`;
}

async function exportWordsToFile(): Promise<void> {
  const path = await save({
    defaultPath: "rustle-words.json",
    filters: [{ name: "JSON", extensions: ["json"] }],
  });
  if (!path) {
    return;
  }
  const body = JSON.stringify(
    {
      kind: "rustle-words",
      version: 1,
      corrections: trimmedCorrections(),
      history: dictationHistory.slice(0, HISTORY_LIMIT),
    },
    null,
    2,
  );
  await writeUtf8Path(path, `${body}\n`);
  setWordsFileNote("Exported corrections and history.");
}

async function importWordsFromFile(): Promise<void> {
  const chosen = await open({
    multiple: false,
    filters: [{ name: "JSON", extensions: ["json"] }],
  });
  if (!chosen || Array.isArray(chosen)) {
    return;
  }
  const parsed: unknown = JSON.parse(await readUtf8Path(chosen));
  const incomingCorrections = correctionsFromUnknown(parsed);
  const incomingHistory = historyFromUnknown(parsed);
  if (incomingCorrections.length === 0 && incomingHistory.length === 0) {
    throw new Error("file has no corrections or history");
  }
  const correctionsAdded = mergeImportedCorrections(incomingCorrections);
  const historyAdded = mergeImportedHistory(incomingHistory);
  renderCorrections();
  renderHistory();
  await persistCorrections();
  setWordsFileNote(importedWordsSummary(correctionsAdded, historyAdded));
}

function correctionMatchesSearch(rule: Correction, query: string): boolean {
  if (query === "") {
    return true;
  }
  const spoken = rule.spoken.toLocaleLowerCase();
  const written = rule.written.toLocaleLowerCase();
  return spoken.includes(query) || written.includes(query);
}

function visibleCorrections(): Correction[] {
  const query = elements.correctionsSearch.value.trim().toLocaleLowerCase();
  return corrections.filter((rule) => correctionMatchesSearch(rule, query));
}

function renderCorrections(): void {
  const query = elements.correctionsSearch.value.trim();
  const visible = visibleCorrections();
  elements.correctionsList.replaceChildren();
  if (visible.length === 0) {
    const empty = document.createElement("p");
    empty.className = "field-hint corrections-empty";
    empty.textContent = query === "" ? "No corrections yet." : "No corrections match.";
    elements.correctionsList.appendChild(empty);

    return;
  }
  for (const rule of visible) {
    const row = document.createElement("div");
    row.className = "correction-row";

    const spoken = document.createElement("input");
    spoken.type = "text";
    spoken.placeholder = "heard as…";
    spoken.value = rule.spoken;
    keepLettersAsTyped(spoken);
    spoken.addEventListener("input", (event) => {
      const target = event.target;
      if (target instanceof HTMLInputElement) {
        rule.spoken = target.value;
      }
    });

    const arrow = document.createElement("span");
    arrow.className = "correction-arrow";
    arrow.textContent = "→";

    const written = document.createElement("input");
    written.type = "text";
    written.placeholder = "write as…";
    written.value = rule.written;
    keepLettersAsTyped(written);
    written.addEventListener("input", (event) => {
      const target = event.target;
      if (target instanceof HTMLInputElement) {
        rule.written = target.value;
      }
    });

    const remove = document.createElement("button");
    remove.className = "correction-remove";
    remove.type = "button";
    remove.textContent = "✕";
    remove.addEventListener("click", () => {
      const index = corrections.indexOf(rule);
      if (index >= 0) {
        corrections.splice(index, 1);
      }
      renderCorrections();
    });

    row.append(spoken, arrow, written, remove);
    elements.correctionsList.appendChild(row);
  }

}

function isHotkeyChoice(value: string): value is HotkeyChoice {
  return hotkeyChoices.some((choice) => choice.value === value);
}

function populateHotkeys(selectedValue: HotkeyChoice): void {
  const selected = isHotkeyChoice(selectedValue)
    ? selectedValue
    : (hotkeyChoices[0]?.value ?? "RightControl");
  elements.hotkeySelect.replaceChildren();
  for (const choice of hotkeyChoices) {
    const option = document.createElement("option");
    option.value = choice.value;
    option.textContent = choice.label;
    option.selected = choice.value === selected;
    elements.hotkeySelect.appendChild(option);
  }
}

async function populateMicrophones(selectedName: string | null): Promise<void> {
  const names = await listMicrophones().catch(() => [] as string[]);
  elements.microphoneSelect.replaceChildren();

  const defaultOption = document.createElement("option");
  defaultOption.value = "";
  defaultOption.textContent = "System default";
  elements.microphoneSelect.appendChild(defaultOption);

  for (const name of names) {
    const option = document.createElement("option");
    option.value = name;
    option.textContent = name;
    option.selected = name === selectedName;
    elements.microphoneSelect.appendChild(option);
  }
}

async function populateModels(): Promise<void> {
  modelCatalog = await listModels().catch(() => [] as ModelChoice[]);
  elements.modelSelect.replaceChildren();

  for (const model of modelCatalog) {
    const option = document.createElement("option");
    option.value = model.file_name;
    option.textContent = model.installed
      ? `${model.label} · installed`
      : `${model.label} · ${model.approximate_download} (not downloaded)`;
    option.selected = model.file_name === selectedModelFileName;
    elements.modelSelect.appendChild(option);
  }

  updateModelDownloadButton();

}

function selectedModel(): ModelChoice | undefined {
  return modelCatalog.find((model) => model.file_name === elements.modelSelect.value);
}

function updateModelDownloadButton(): void {
  const model = selectedModel();
  elements.modelDownload.hidden = !(model && !model.installed);
}

async function downloadSelectedModel(): Promise<void> {
  const model = selectedModel();
  if (!model) {
    return;
  }
  elements.modelDownload.disabled = true;
  elements.modelDownload.textContent = "Downloading…";
  elements.downloadStatus.textContent = `Starting ${model.label}…`;
  try {
    await downloadModel(model.file_name, model.download_url);
    elements.downloadStatus.textContent = `${model.label} installed.`;
    await populateModels();
  } catch (error) {
    elements.downloadStatus.textContent = `Download failed: ${String(error)}`;
  } finally {
    elements.modelDownload.disabled = false;
    elements.modelDownload.textContent = "Download";
  }
}

function setStatus(text: string, className: string): void {
  elements.statusPill.textContent = text;
  elements.statusPill.className = `status-pill ${className}`;
}

function statusSnippet(text: string | undefined): string {
  const trimmed = (text ?? "").trim();
  if (trimmed === "") {
    return "Listening";
  }
  if (trimmed.length <= 36) {
    return trimmed;
  }
  return `${trimmed.slice(0, 36)}…`;
}

const ACCESSIBILITY_PROBLEM_WORDS = [
  "accessibility",
  "insert",
  "paste",
  "keystroke",
  "permission",
  "not allowed",
  "not permitted",
  "trusted",
  "system events",
];

function insertBannerAction(message: string): {
  label: string;
  pane: PermissionPane;
} | undefined {
  const lower = message.toLowerCase();
  if (
    lower.includes("microphone") ||
    lower.includes("recording") ||
    lower.includes("audio") ||
    lower.includes("coreaudio")
  ) {
    return { label: "Open Microphone settings", pane: "microphone" };
  }
  if (lower.includes("input monitoring")) {
    return { label: "Open Input Monitoring settings", pane: "listen" };
  }
  if (!ACCESSIBILITY_PROBLEM_WORDS.some((word) => lower.includes(word))) {
    return undefined;
  }
  if (platformName === "windows") {
    return { label: "Open microphone settings", pane: "microphone" };
  }
  return { label: "Open Accessibility settings", pane: "accessibility" };
}

function setInsertNote(text: string | undefined): void {
  const message = (text ?? "").trim();
  elements.insertNote.textContent = message;
  elements.insertBanner.hidden = message === "";
  if (message !== "") {
    const action = insertBannerAction(message);
    elements.openAccessibility.hidden = action === undefined;
    if (action !== undefined) {
      elements.openAccessibility.textContent = action.label;
      insertBannerPane = action.pane;
    }
  }

}

function applyStatusEvent(payload: DictationStatusEvent): void {
  switch (payload.kind) {
    case "listening":
      setStatus("Listening", "status-live");
      break;
    case "partial":
      setStatus(statusSnippet(payload.text), "status-live");
      showLastTranscript(payload.text ?? "", false);
      break;
    case "transcribing":
      setStatus("Transcribing", "status-work");
      break;
    case "typed":
      setStatus("Typed", "status-live");
      setInsertNote("");
      addHistoryEntry(payload.text);
      if (isPhone()) {
        phoneMicFinishesOnTap = false;
        setPhoneMicHeld(false, "Hold to talk");
      }
      break;
    case "settings_preview":
      showLastTranscript(payload.text ?? "", false);
      break;
    case "needs_permission":
      setInsertNote(payload.text);
      break;
    case "failed":
      setStatus("Error", "status-fail");
      setInsertNote(payload.text);
      if (isPhone()) {
        phoneMicFinishesOnTap = false;
        setPhoneMicHeld(false, "Hold to talk");
      }
      break;
    case "idle":
      setStatus("Idle", "status-idle");
      if (isPhone() && !phoneMicFinishesOnTap) {
        setPhoneMicHeld(false, "Hold to talk");
      }
      break;
  }
}

async function saveSettings(hideWindow = true): Promise<void> {
  const microphoneValue = elements.microphoneSelect.value;
  const chosenModel = selectedModel();
  const installedFallback =
    modelCatalog.find((model) => model.installed)?.file_name ?? DEFAULT_MODEL_FILE_NAME;
  const modelFileName =
    chosenModel && chosenModel.installed ? chosenModel.file_name : installedFallback;
  if (chosenModel && !chosenModel.installed) {
    elements.saveNote.textContent = `${chosenModel.label} isn't downloaded yet, keeping ${modelFileName}`;
  }

  const selectedHotkey = elements.hotkeySelect.value;
  if (!isHotkeyChoice(selectedHotkey)) {
    elements.saveNote.textContent = "Could not save: unknown hotkey";
    return;
  }

  const config = {
    hotkey: selectedHotkey,
    model_file_name: modelFileName,
    input_device_name: microphoneValue === "" ? null : microphoneValue,
    launch_at_login: elements.launchToggle.checked,
    press_enter_on_release: elements.enterToggle.checked,
    silence_other_audio_while_holding: elements.silenceAudioToggle.checked,
    corrections: corrections
      .map((rule) => ({ spoken: rule.spoken.trim(), written: rule.written.trim() }))
      .filter((rule) => rule.spoken !== ""),
  };

  elements.saveButton.disabled = true;
  try {
    await saveAndApplyConfig(config, hideWindow);
    elements.saveNote.textContent = hideWindow
      ? "Saved."
      : `Using ${elements.hotkeySelect.selectedOptions[0]?.textContent ?? "that key"}.`;
  } catch (error) {
    elements.saveNote.textContent = `Could not save: ${String(error)}`;
  } finally {
    elements.saveButton.disabled = false;
  }
}

function setUpTabs(): void {
  const tabs = document.querySelectorAll<HTMLButtonElement>(".tab");
  const panels = document.querySelectorAll<HTMLElement>(".tab-panel");
  tabs.forEach((tab) => {
    tab.addEventListener("click", () => {
      tabs.forEach((other) => other.classList.toggle("is-active", other === tab));
      const target = `panel-${tab.getAttribute("data-tab") ?? ""}`;
      panels.forEach((panel) => panel.classList.toggle("is-active", panel.id === target));

    });
  });
}

function renderSetupStatus(status: MacosSetupStatus): void {
  if (platformName !== "macos") {
    elements.setupBanner.hidden = true;
    return;
  }
  const microphone = status.microphone !== false;
  const ready =
    status.in_applications && status.listen && status.accessibility && microphone;
  elements.setupBanner.hidden = ready;
  elements.setupInstall.hidden = status.in_applications;
  elements.setupStuckHint.hidden = status.listen && status.accessibility;
  const rows: Array<[boolean, string, PermissionPane | null]> = [
    [status.in_applications, "Installed in Applications", null],
    [status.listen, "Input Monitoring: hears the hotkey in other apps", "listen"],
    [status.accessibility, "Accessibility: types into the app you are using", "accessibility"],
    [microphone, "Microphone: records what you say", "microphone"],
  ];
  elements.setupList.replaceChildren();
  for (const [ok, label, pane] of rows) {
    const item = document.createElement("li");
    item.className = ok ? "setup-item is-done" : "setup-item is-needed";
    const mark = document.createElement("span");
    mark.className = "setup-mark";
    mark.textContent = ok ? "✓" : "✕";
    const text = document.createElement("span");
    text.textContent = label;
    item.append(mark, text);
    if (!ok && pane !== null) {
      const openPane = document.createElement("button");
      openPane.type = "button";
      openPane.className = "setup-open";
      openPane.textContent = "Open settings";
      openPane.addEventListener("click", () => {
        void openPermissionSettings(pane);
      });
      item.appendChild(openPane);
    }
    elements.setupList.appendChild(item);
  }
  if (ready) {
    elements.setupNote.textContent = "Setup is complete.";
  } else if (status.listen && status.accessibility && !microphone) {
    elements.setupNote.textContent =
      "Allow the microphone, then hold the push-to-talk key.";
  } else if (status.listen && status.accessibility) {
    elements.setupNote.textContent = "Permissions are on. Restarting…";
  } else {
    elements.setupNote.textContent =
      "Turn on the switches macOS shows, then wait. Rustle will restart itself.";
  }

}

async function refreshSetupStatus(): Promise<void> {
  if (platformName !== "macos") {
    elements.setupBanner.hidden = true;
    return;
  }
  try {
    renderSetupStatus(await macosSetupStatus());
  } catch {
    elements.setupBanner.hidden = true;
  }
}

function eventMatchesPushToTalk(event: KeyboardEvent, hotkey: string): boolean {
  switch (hotkey) {
    case "F8":
      return event.code === "F8" || event.key === "F8" || event.key === "MediaPlayPause";
    case "F9":
      return event.code === "F9" || event.key === "F9" || event.key === "MediaTrackNext";
    case "RightControl":
      return event.code === "ControlRight";
    case "RightOption":
      return event.code === "AltRight";
    default:
      return false;
  }
}

function isPhone(): boolean {
  return platformName === "ios" || platformName === "android";
}

let phoneMicIsHeld = false;
let phoneMicFinishesOnTap = false;

function setPhoneMicHeld(held: boolean, caption: string): void {
  phoneMicIsHeld = held;
  elements.holdToTalk.classList.toggle("is-held", held);
  elements.holdMicCaption.textContent = caption;
}

function listenForHoldToTalkOnAPhone(): void {
  if (!isPhone()) {
    return;
  }
  elements.holdPad.hidden = false;
  const start = (event: Event) => {
    event.preventDefault();
    if (phoneMicFinishesOnTap) {
      phoneMicFinishesOnTap = false;
      setPhoneMicHeld(false, "Hold to talk");
      void notifyHotkeyEdge(false);
      return;
    }
    setPhoneMicHeld(true, "Listening…");
    void notifyHotkeyEdge(true);
  };
  const stop = (event: Event) => {
    event.preventDefault();
    if (phoneMicFinishesOnTap || !phoneMicIsHeld) {
      return;
    }
    setPhoneMicHeld(false, "Hold to talk");
    void notifyHotkeyEdge(false);
  };
  elements.holdToTalk.addEventListener("pointerdown", start);
  window.addEventListener("pointerup", stop);
  window.addEventListener("pointercancel", stop);
  void listenForPhoneDictate(() => {
    phoneMicFinishesOnTap = true;
    setPhoneMicHeld(true, "Tap to finish");
  });
  elements.copyTranscript.addEventListener("click", () => {
    const text = elements.liveTranscript.value.trim();
    if (text === "") {
      return;
    }
    void navigator.clipboard.writeText(text).then(
      () => {
        elements.copyTranscript.textContent = "Copied";
        window.setTimeout(() => {
          elements.copyTranscript.textContent = "Copy transcript";
        }, 1200);
      },
      () => {
        elements.copyTranscript.textContent = "Could not copy";
      },
    );
  });
}

function listenForPushToTalkInThisWindow(): void {
  if (platformName !== "windows") {
    return;
  }
  window.addEventListener(
    "keydown",
    (event) => {
      if (event.repeat) {
        return;
      }
      if (!eventMatchesPushToTalk(event, elements.hotkeySelect.value)) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      void notifyHotkeyEdge(true);
    },
    true,
  );
  window.addEventListener(
    "keyup",
    (event) => {
      if (!eventMatchesPushToTalk(event, elements.hotkeySelect.value)) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      void notifyHotkeyEdge(false);
    },
    true,
  );
}

function applyPlatformCopy(): void {
  document.documentElement.dataset.os = platformName;
  elements.enterCaption.textContent =
    platformName === "macos"
      ? "Press Return when you release the key"
      : "Press Enter when you release the key";
  elements.openAccessibility.textContent =
    platformName === "macos"
      ? "Open Accessibility settings"
      : platformName === "windows"
        ? "Open microphone settings"
        : "Open system settings";
  elements.hotkeyHint.textContent =
    platformName === "windows"
      ? "Hold to talk, release to type. On a Mac keyboard use Fn with F8 or F9. Parallels captures Right Control as its host key, so pick Right Alt or F9 there."
      : "Hold to talk, release to type into the focused app.";
}

function restoreCheckUpdatesLabelSoon(): void {
  window.setTimeout(() => {
    elements.checkUpdates.disabled = false;
    elements.checkUpdates.textContent = "Check for updates";
  }, 4000);
}

function showGeneralTab(): void {
  document.querySelector<HTMLButtonElement>('[data-tab="general"]')?.click();
}

async function checkForAvailableUpdate(startedByTheUser: boolean): Promise<void> {
  elements.checkUpdates.disabled = true;
  if (startedByTheUser) {
    elements.checkUpdates.textContent = "Checking…";
  }
  let checkFailed = false;
  try {
    pendingUpdate = await checkForAppUpdate();
  } catch {
    pendingUpdate = null;
    checkFailed = true;
  }
  if (!pendingUpdate) {
    elements.updateBanner.hidden = true;
    if (startedByTheUser) {
      elements.checkUpdates.textContent = checkFailed ? "Check failed" : "Up to date";
      restoreCheckUpdatesLabelSoon();
    } else {
      elements.checkUpdates.disabled = false;
    }

    return;
  }
  elements.checkUpdates.textContent = `Update to ${pendingUpdate.version}`;
  elements.checkUpdates.disabled = false;
  elements.updateNote.textContent = `Version ${pendingUpdate.version} is available.`;
  elements.installUpdate.hidden = false;
  elements.installUpdate.disabled = false;
  elements.installUpdate.textContent = "Install update";
  elements.updateBanner.hidden = false;
  if (startedByTheUser) {
    showGeneralTab();
  }

}

async function installAvailableUpdate(): Promise<void> {
  if (!pendingUpdate) {
    return;
  }
  elements.installUpdate.disabled = true;
  elements.installUpdate.textContent = "Installing…";
  elements.updateNote.textContent = `Downloading ${pendingUpdate.version}…`;
  try {
    await downloadAndInstallAppUpdate(pendingUpdate);
    elements.updateNote.textContent = "Restarting…";
    await relaunchApp();
  } catch (error) {
    elements.updateNote.textContent = `Update failed: ${String(error)}`;
    elements.installUpdate.disabled = false;
    elements.installUpdate.textContent = "Install update";
  }
}

function fallbackConfig(): Config {
  return {
    hotkey: hotkeyChoices[0]?.value ?? "RightControl",
    model_file_name: DEFAULT_MODEL_FILE_NAME,
    input_device_name: null,
    launch_at_login: false,
    press_enter_on_release: false,
    silence_other_audio_while_holding: true,
    corrections: [],
  };
}

async function initialise(): Promise<void> {
  platformName = await hostPlatform().catch(hostOsFromUserAgent);
  const listedHotkeys = await listHotkeyChoices().catch(() => [] as HotkeyOption[]);
  if (listedHotkeys.length > 0) {
    hotkeyChoices = listedHotkeys;
  }
  applyPlatformCopy();
  listenForPushToTalkInThisWindow();
  listenForHoldToTalkOnAPhone();
  await refreshSetupStatus();
  await listenForMacosSetup(renderSetupStatus);
  elements.setupPermissions.addEventListener("click", () => {
    void requestDictationPermissions();
  });
  elements.setupInstall.addEventListener("click", () => {
    void installIntoApplications().catch((error) => {
      elements.setupNote.textContent = `Could not install: ${String(error)}`;
    });
  });
  if (platformName === "macos") {
    window.setInterval(() => {
      void refreshSetupStatus();
    }, 1500);
  }
  populateHotkeys(hotkeyChoices[0]?.value ?? "RightControl");
  const config = await getConfig().catch(fallbackConfig);
  selectedModelFileName = config.model_file_name;
  try {
    elements.appVersion.textContent = await getAppVersion();
  } catch {
    elements.appVersion.textContent = "";
  }

  populateHotkeys(config.hotkey);
  await populateMicrophones(config.input_device_name);
  await populateModels();
  elements.enterToggle.checked = config.press_enter_on_release;
  elements.launchToggle.checked = config.launch_at_login;
  elements.silenceAudioToggle.checked = config.silence_other_audio_while_holding !== false;

  elements.modelSelect.addEventListener("change", () => {
    selectedModelFileName = elements.modelSelect.value;
    updateModelDownloadButton();
  });
  elements.modelDownload.addEventListener("click", () => {
    void downloadSelectedModel();
  });

  corrections = config.corrections.map((rule) => ({
    spoken: rule.spoken,
    written: rule.written,
  }));
  renderCorrections();
  elements.correctionsSearch.addEventListener("input", () => {
    renderCorrections();
  });
  elements.addCorrection.addEventListener("click", () => {
    elements.correctionsSearch.value = "";
    corrections.push({ spoken: "", written: "" });
    renderCorrections();
    const spokenField = elements.correctionsList.querySelector(
      ".correction-row:last-child input",
    );
    if (spokenField instanceof HTMLInputElement) {
      spokenField.focus();
      spokenField.scrollIntoView({ block: "nearest" });
    }
  });
  const exportWords = () => {
    void exportWordsToFile().catch((error) => {
      setWordsFileNote(`Could not export: ${String(error)}`);
    });
  };
  const importWords = () => {
    void importWordsFromFile().catch((error) => {
      setWordsFileNote(`Could not import: ${String(error)}`);
    });
  };
  elements.exportCorrections.addEventListener("click", exportWords);
  elements.importCorrections.addEventListener("click", importWords);
  elements.exportHistory.addEventListener("click", exportWords);
  elements.importHistory.addEventListener("click", importWords);

  const enabled = await getDictationEnabled().catch(() => true);
  elements.dictationToggle.checked = enabled;
  elements.dictationCaption.textContent = enabled
    ? "Listening for the hotkey"
    : "Paused";

  elements.dictationToggle.addEventListener("change", () => {
    void (async () => {
      const on = elements.dictationToggle.checked;
      await setDictationEnabled(on);
      elements.dictationCaption.textContent = on
        ? "Listening for the hotkey"
        : "Paused";
    })();
  });

  elements.hotkeySelect.addEventListener("change", () => {
    void saveSettings(false);
  });
  elements.saveButton.addEventListener("click", () => {
    void saveSettings();
  });
  elements.openAccessibility.addEventListener("click", () => {
    void openPermissionSettings(insertBannerPane);
  });
  elements.installUpdate.addEventListener("click", () => {
    void installAvailableUpdate();
  });
  elements.checkUpdates.addEventListener("click", () => {
    if (pendingUpdate) {
      showGeneralTab();
      return;
    }
    void checkForAvailableUpdate(true);
  });
  void checkForAvailableUpdate(false);

  await listenForDictationStatus(applyStatusEvent);
  await listenForModelDownloadProgress((progress) => {
    if (typeof progress.percent === "number") {
      elements.downloadStatus.textContent = `Downloading… ${progress.percent.toFixed(0)}%`;
    }
  });

  dictationHistory = await loadHistory();
  saveHistory();
  renderHistory();
  const savedTranscript = await loadLastTranscript();
  if (savedTranscript !== "") {
    showLastTranscript(savedTranscript, false);
  } else if (dictationHistory[0]) {
    showLastTranscript(dictationHistory[0].text, true);
  }
  elements.liveTranscript.addEventListener("input", () => {
    persistLastTranscript(elements.liveTranscript.value);
  });
  elements.liveTranscript.addEventListener("focus", () => {
    elements.liveTranscript.scrollTop = elements.liveTranscript.scrollHeight;
  });
  elements.clearCorrections.addEventListener("click", () => {
    corrections = [];
    renderCorrections();
    void persistCorrections().catch(() => {
      return;
    });
  });
  elements.clearHistory.addEventListener("click", () => {
    dictationHistory = [];
    saveHistory();
    renderHistory();
  });
  elements.wordReplaceCancel.addEventListener("click", () => {
    closeWordReplacement();
  });
  elements.wordReplaceSave.addEventListener("click", () => {
    void saveWordReplacement();
  });
  keepLettersAsTyped(elements.correctionsSearch);
  keepLettersAsTyped(elements.wordReplaceTo);
  elements.wordReplaceTo.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      void saveWordReplacement();
    }
    if (event.key === "Escape") {
      event.preventDefault();
      closeWordReplacement();
    }
  });
  elements.wordReplace.addEventListener("click", (event) => {
    if (event.target === elements.wordReplace) {
      closeWordReplacement();
    }
  });
  setUpTabs();

}

void initialise().catch((error) => {
  populateHotkeys(hotkeyChoices[0]?.value ?? "RightControl");
  void populateMicrophones(null);
  void populateModels();
  elements.saveNote.textContent = `Could not load settings: ${String(error)}`;
});
