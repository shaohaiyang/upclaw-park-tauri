use serde::Serialize;
use std::process::Command;
use tauri::{Manager, WindowEvent};

const SCRIPT_PATH: &str = ".run/upclaw.sh";

const HTML: &str = r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
    <meta charset="UTF-8">
    <title>UPClaw公园</title>
    <style>
        * { margin: 0; padding: 0; box-sizing: border-box; }
        body {
            font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "Microsoft YaHei", sans-serif;
            background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
            min-height: 100vh;
            display: flex;
            justify-content: center;
            align-items: center;
            padding: 20px;
        }
        .container {
            background: white;
            border-radius: 16px;
            box-shadow: 0 20px 60px rgba(0, 0, 0, 0.3);
            padding: 32px;
            width: 100%;
            max-width: 380px;
        }
        .title { text-align: center; color: #333; font-size: 24px; font-weight: 600; margin-bottom: 24px; }
        .status-box { background: #f5f5f5; border-radius: 12px; padding: 20px; text-align: center; margin-bottom: 24px; }
        .status-label { color: #666; font-size: 14px; margin-bottom: 8px; }
        .status-value { display: flex; align-items: center; justify-content: center; gap: 8px; font-size: 18px; font-weight: 600; }
        .status-dot { width: 12px; height: 12px; border-radius: 50%; }
        .status-dot.stopped { background: #999; }
        .status-dot.starting { background: #f59e0b; animation: pulse 1s infinite; }
        .status-dot.running { background: #10b981; }
        @keyframes pulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.5; } }
        .buttons { display: flex; gap: 12px; margin-bottom: 24px; }
        .btn { flex: 1; padding: 14px 20px; border: none; border-radius: 10px; font-size: 16px; font-weight: 600; cursor: pointer; transition: all 0.2s; }
        .btn:active { transform: scale(0.98); }
        .btn-start { background: #10b981; color: white; }
        .btn-start:disabled { background: #9ca3af; cursor: not-allowed; }
        .btn-stop { background: #ef4444; color: white; }
        .btn-stop:disabled { background: #fca5a5; cursor: not-allowed; }
        .vnc-section { background: #f5f5f5; border-radius: 12px; padding: 16px; text-align: center; }
        .vnc-label { color: #666; font-size: 14px; margin-bottom: 8px; }
        .vnc-url { color: #667eea; font-size: 14px; margin-bottom: 12px; word-break: break-all; }
        .btn-vnc { display: inline-block; padding: 10px 20px; background: #667eea; color: white; border: none; border-radius: 8px; font-size: 14px; font-weight: 500; cursor: pointer; }
        .btn-vnc:disabled { background: #c7d2fe; color: #a3aecf; cursor: not-allowed; }
    </style>
</head>
<body>
    <div class="container">
        <h1 class="title">UPClaw公园</h1>
        <div class="status-box">
            <div class="status-label">状态</div>
            <div class="status-value"><span class="status-dot" id="statusDot"></span><span id="statusText">已停止</span></div>
        </div>
        <div class="buttons">
            <button class="btn btn-start" id="btnStart">启动</button>
            <button class="btn btn-stop" id="btnStop" disabled>停止</button>
        </div>
        <div class="vnc-section">
            <div class="vnc-label">VNC:</div>
            <div class="vnc-url">http://127.0.0.1:5001</div>
            <button class="btn-vnc" id="btnVnc" disabled>打开 VNC 桌面</button>
        </div>
    </div>
    <script>
        const VNC_URL = "http://127.0.0.1:5001";
        const { invoke } = window.__TAURI__.core;
        async function checkStatus() {
            try {
                const data = await invoke('get_status');
                let state = 'stopped';
                if (data.process_exists) state = data.port_open ? 'running' : 'starting';
                setState(state, data.port_open);
            } catch (e) { setState('stopped', false); }
        }
        function setState(state, portOpen) {
            document.getElementById('statusDot').className = 'status-dot ' + state;
            const texts = {'stopped':'已停止','starting':'启动中','running':'运行中'};
            document.getElementById('statusText').textContent = texts[state];
            document.getElementById('btnStart').disabled = state !== 'stopped';
            document.getElementById('btnStop').disabled = state === 'stopped';
            document.getElementById('btnVnc').disabled = state !== 'running' || !portOpen;
        }
        async function startQemu() { setState('starting', false); await invoke('start_qemu'); setTimeout(checkStatus, 10000); }
        async function stopQemu() { await invoke('stop_qemu'); setState('stopped', false); }
        async function openVnc() { await invoke('open_url', {url: VNC_URL}); }
        document.getElementById('btnStart').onclick = startQemu;
        document.getElementById('btnStop').onclick = stopQemu;
        document.getElementById('btnVnc').onclick = openVnc;
        checkStatus();
        setInterval(checkStatus, 3000);
    </script>
</body>
</html>"#;

#[derive(Clone, Serialize)]
struct Status {
    process_exists: bool,
    port_open: bool,
}

fn check_process() -> bool {
    let output = Command::new("pgrep")
        .args(["-x", "qemu-system-"])
        .output();
    
    match output {
        Ok(o) => !o.stdout.is_empty(),
        Err(_) => false,
    }
}

#[tauri::command]
async fn get_status() -> Result<Status, String> {
    let process_exists = check_process();
    
    let port_open = if process_exists {
        use tokio::net::TcpStream;
        use tokio::time::{timeout, Duration};
        
        match timeout(Duration::from_secs(1), TcpStream::connect("127.0.0.1:5001")).await {
            Ok(Ok(_)) => true,
            _ => false,
        }
    } else {
        false
    };
    
    Ok(Status {
        process_exists,
        port_open,
    })
}

#[tauri::command]
async fn start_qemu() -> Result<String, String> {
    let script = if std::path::Path::new(SCRIPT_PATH).exists() {
        SCRIPT_PATH
    } else {
        "./run/upclaw.sh"
    };
    
    tokio::process::Command::new("bash")
        .arg(script)
        .arg("Start")
        .spawn()
        .map_err(|e| e.to_string())?;
    
    Ok("已启动".to_string())
}

#[tauri::command]
async fn stop_qemu() -> Result<String, String> {
    tokio::process::Command::new("pkill")
        .args(["-9", "-x", "qemu-system-"])
        .spawn()
        .map_err(|e| e.to_string())?;
    
    Ok("已停止".to_string())
}

#[tauri::command]
async fn open_url(url: String) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open").arg(&url).spawn().map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/c", "start", &url])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    
    Ok("已打开".to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .setup(|app| {
            let window = app.get_webview_window("main").expect("no main window");
            
            std::thread::sleep(std::time::Duration::from_millis(500));
            
            let _ = window.eval("document.body.style.backgroundColor = '#667eea'; document.body.innerHTML = '<h1 style=\"color:white;text-align:center;margin-top:100px;\">Loading...</h1>';");
            
            std::thread::sleep(std::time::Duration::from_millis(500));
            
            let _ = window.eval(&format!("document.body.innerHTML = `{}`;", HTML.replace("`", "\\`")));
            
            let _ = window.show();
            let _ = window.set_focus();
            
            #[cfg(target_os = "macos")]
            {
                use std::process::Command;
                let _ = Command::new("osascript")
                    .args(["-e", "tell app \"Finder\" to activate"])
                    .spawn();
            }
            
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            start_qemu,
            stop_qemu,
            open_url
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}