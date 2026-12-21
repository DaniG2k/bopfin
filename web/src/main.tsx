import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import "./themes";
import { App } from "./App";
import { ThemeProvider } from "./context/ThemeContext";

const container = document.getElementById("root");
if (!container) throw new Error("Bopfin: #root element is missing from index.html");

createRoot(container).render(
  <StrictMode>
    <ThemeProvider>
      <App />
    </ThemeProvider>
  </StrictMode>,
);
