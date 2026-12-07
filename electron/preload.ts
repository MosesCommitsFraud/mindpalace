// Exposes window.mindpalace (see src/shared/api.ts) to the renderer.
import { contextBridge, ipcRenderer, type IpcRendererEvent } from "electron";
import type { CliInstallProgress, MindpalaceApi, UpdateState } from "../src/shared/api";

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
    pickLocalIcon: () => ipcRenderer.invoke("providers:pickLocalIcon"),
  },

  updates: {
    state: () => ipcRenderer.invoke("updates:getState"),
    check: () => ipcRenderer.invoke("updates:check"),
    download: () => ipcRenderer.invoke("updates:download"),
    install: () => ipcRenderer.invoke("updates:install"),
    onState: (cb) => subscribe<UpdateState>("updates:state", cb),
  },

  window: {
    setBadge: (count, dataUrl) => ipcRenderer.send("window:setBadge", count, dataUrl),
    onQuickCapture: (cb) => subscribe<void>("window:quickCapture", () => cb()),
    openExternal: (url) => ipcRenderer.send("window:openExternal", url),
  },
};

contextBridge.exposeInMainWorld("mindpalace", api);
