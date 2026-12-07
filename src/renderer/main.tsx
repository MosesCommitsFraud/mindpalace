import { createRoot } from "react-dom/client";
import { App } from "./App";
import { QuickCaptureApp } from "./components/QuickCapture";
import "./devbench.css";

// The quick-capture window loads the same page with #quick.
const quick = location.hash === "#quick";
if (quick) document.documentElement.classList.add("quick-capture");
createRoot(document.getElementById("root")!).render(quick ? <QuickCaptureApp /> : <App />);
