import { join } from 'node:path'
import { app, BrowserWindow, ipcMain, session } from 'electron'
import { createLibrary } from './library'

function registerLibrary(): void {
  const library = createLibrary(join(app.getPath('userData'), 'biblioteca'))
  ipcMain.handle('library:add', (_event, name: unknown, bytes: unknown, modifiedAt: unknown) => {
    if (typeof name !== 'string' || !(bytes instanceof Uint8Array)) throw new Error('Archivo no válido')
    return library.add(name, bytes, Number(modifiedAt))
  })
  ipcMain.handle('library:list', () => library.list())
  ipcMain.handle('library:read', (_event, id: unknown) => library.read(String(id)))
  ipcMain.handle('library:saveSummary', (_event, id: unknown, summary) => library.saveSummary(String(id), summary))
}

function createWindow(): void {
  const window = new BrowserWindow({
    width: 1280,
    height: 800,
    minWidth: 860,
    minHeight: 560,
    show: false,
    autoHideMenuBar: true,
    backgroundColor: '#14181b',
    webPreferences: {
      preload: join(import.meta.dirname, '../preload/index.cjs'),
      sandbox: true,
      contextIsolation: true,
      nodeIntegration: false
    }
  })
  window.once('ready-to-show', () => window.show())
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }))
  window.webContents.on('will-navigate', (event) => event.preventDefault())

  const devServer = process.env.ELECTRON_RENDERER_URL
  if (devServer) void window.loadURL(devServer)
  else void window.loadFile(join(import.meta.dirname, '../renderer/index.html'))
}

// Las pruebas usan una carpeta de datos propia.
if (process.env.ANALIZADOR_DATOS) app.setPath('userData', process.env.ANALIZADOR_DATOS)

// Dos ventanas a la vez podrían pisarse la biblioteca.
if (!app.requestSingleInstanceLock()) {
  app.quit()
} else {
  app.on('second-instance', () => {
    const [window] = BrowserWindow.getAllWindows()
    if (window?.isMinimized()) window.restore()
    window?.focus()
  })
  app.on('window-all-closed', () => app.quit())
  void app.whenReady().then(() => {
    session.defaultSession.setPermissionRequestHandler((_contents, _permission, allow) => allow(false))
    registerLibrary()
    createWindow()
  })
}
