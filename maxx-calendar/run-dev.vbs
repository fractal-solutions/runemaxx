Set sh = CreateObject("WScript.Shell")
sh.CurrentDirectory = "C:\dev\maxx-calendar"
sh.Run "cmd /c node node_modules\vite\bin\vite.js --host 127.0.0.1 --port 5173 --strictPort > dev.log 2>&1", 0, False
