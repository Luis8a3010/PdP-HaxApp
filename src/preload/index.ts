import { contextBridge, ipcRenderer } from 'electron'
import type { LibraryApi } from '../shared/library'

const api: LibraryApi = {
  add: (name, bytes, modifiedAt) => ipcRenderer.invoke('library:add', name, bytes, modifiedAt),
  list: () => ipcRenderer.invoke('library:list'),
  read: (id) => ipcRenderer.invoke('library:read', id),
  saveSummary: (id, summary) => ipcRenderer.invoke('library:saveSummary', id, summary)
}

contextBridge.exposeInMainWorld('api', api)
