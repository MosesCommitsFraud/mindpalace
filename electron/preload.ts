// Exposes window.mindpalace (see src/shared/api.ts) to the renderer.
import { contextBridge, ipcRenderer, type IpcRendererEvent } from "electron";
import type { CliInstallProgress, LocalModelProgress, MindpalaceApi, QuickCapturePayload, ReminderAction, UpdateState, WindowState } from "../src/shared/api";

function subscribe<T>(channel: string, cb: (payload: T) => void): () => void {
  const listener = (_e: IpcRendererEvent, payload: T) => cb(payload);
  ipcRenderer.on(channel, listener);
  return () => {
    ipcRenderer.removeListener(channel, listener);
  };
}

const api: MindpalaceApi = {
  platform: process.platform,
  appVersion: () => ipcRenderer.invoke("app:version"),

  settings: {
    get: () => ipcRenderer.invoke("settings:get"),
    update: (patch) => ipcRenderer.invoke("settings:update", patch),
  },

  storage: {
    pickFolder: () => ipcRenderer.invoke("storage:pickFolder"),
    load: () => ipcRenderer.invoke("storage:load"),
    save: (data, markdown) => ipcRenderer.invoke("storage:save", data, markdown),
    openFolder: () => ipcRenderer.invoke("storage:openFolder"),
    exportZip: (fileName, bytes) => ipcRenderer.invoke("storage:exportZip", fileName, bytes),
    saveAs: (fileName, json) => ipcRenderer.invoke("storage:saveAs", fileName, json),
    importJson: () => ipcRenderer.invoke("storage:importJson"),
    loadChats: () => ipcRenderer.invoke("storage:loadChats"),
    saveChats: (chats) => ipcRenderer.invoke("storage:saveChats", chats),
  },

  ai: {
    run: (req) => ipcRenderer.invoke("ai:run", req),
  },

  providers: {
    status: () => ipcRenderer.invoke("providers:status"),
    usage: () => ipcRenderer.invoke("providers:usage"),
    login: (id) => ipcRenderer.invoke("providers:login", id),
    latestVersion: (id) => ipcRenderer.invoke("providers:latestVersion", id),
    install: (id) => ipcRenderer.invoke("providers:install", id),
    onInstallProgress: (cb) => subscribe<CliInstallProgress>("providers:installProgress", cb),
    usageSummary: (input) => ipcRenderer.invoke("providers:usageSummary", input),
    localModels: () => ipcRenderer.invoke("providers:localModels"),
    localCaps: (refresh?: boolean) => ipcRenderer.invoke("providers:localCaps", !!refresh),
    pickLocalIcon: () => ipcRenderer.invoke("providers:pickLocalIcon"),
  },

  updates: {
    state: () => ipcRenderer.invoke("updates:getState"),
    check: () => ipcRenderer.invoke("updates:check"),
    download: () => ipcRenderer.invoke("updates:download"),
    install: () => ipcRenderer.invoke("updates:install"),
    onState: (cb) => subscribe<UpdateState>("updates:state", cb),
  },

  dictation: {
    status: () => ipcRenderer.invoke("dictation:status"),
    test: () => ipcRenderer.invoke("dictation:test"),
    prepare: () => ipcRenderer.invoke("dictation:prepare"),
    transcribe: (wav) => ipcRenderer.invoke("dictation:transcribe", wav),
    models: () => ipcRenderer.invoke("dictation:models"),
    downloadModel: (id) => ipcRenderer.invoke("dictation:downloadModel", id),
    cancelDownload: (id) => ipcRenderer.invoke("dictation:cancelDownload", id),
    deleteModel: (id) => ipcRenderer.invoke("dictation:deleteModel", id),
    openModelsFolder: () => ipcRenderer.invoke("dictation:openModelsFolder"),
    installRuntime: () => ipcRenderer.invoke("dictation:installRuntime"),
    onModelProgress: (cb) => subscribe<LocalModelProgress>("dictation:modelProgress", cb),
  },

  quick: {
    submit: (payload) => ipcRenderer.invoke("quick:submit", payload),
    hide: () => ipcRenderer.send("quick:hide"),
    resize: (height) => ipcRenderer.send("quick:resize", height),
    onShow: (cb) => subscribe<void>("quick:show", () => cb()),
    takePending: () => ipcRenderer.invoke("quick:takePending"),
    onCapture: (cb) => subscribe<QuickCapturePayload>("quick:capture", cb),
  },

  window: {
    setBadge: (count, dataUrl) => ipcRenderer.send("window:setBadge", count, dataUrl),
    onQuickCapture: (cb) => subscribe<void>("window:quickCapture", () => cb()),
    openExternal: (url) => ipcRenderer.send("window:openExternal", url),
    platform: process.platform,
    control: (action) => ipcRenderer.invoke("window:control", action),
    getState: () => ipcRenderer.invoke("window:getState"),
    onState: (cb) => subscribe<WindowState>("window:state", cb),
  },

  reminders: {
    setSchedule: (items) => ipcRenderer.send("reminders:setSchedule", items),
    test: () => ipcRenderer.invoke("reminders:test"),
    onAction: (cb) => subscribe<ReminderAction>("reminders:action", cb),
  },

  importer: {
    parseFile: (name, bytes) => ipcRenderer.invoke("importer:parseFile", name, bytes),
    parseText: (text, html) => ipcRenderer.invoke("importer:parseText", text, html),
    fromClipboard: () => ipcRenderer.invoke("importer:fromClipboard"),
  },
};

contextBridge.exposeInMainWorld("mindpalace", api);
