const { app, BrowserWindow } = require('electron')

app.whenReady().then(() => {
  const win = new BrowserWindow({
    width: 680, height: 760, useContentSize: true, autoHideMenuBar: true,
    backgroundColor: '#F8FAF9',
    webPreferences: { contextIsolation: true, sandbox: true, nodeIntegration: false },
  })
  win.loadFile('index.html')
})
app.on('window-all-closed', () => app.quit())
