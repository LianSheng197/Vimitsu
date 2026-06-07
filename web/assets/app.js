const browserBody = document.querySelector("#browser-body");
const modal = document.querySelector("#action-modal");
const modalLabel = document.querySelector("#modal-label");
const modalTitle = document.querySelector("#modal-title");
const modalPath = document.querySelector("#modal-path");
const modalBody = document.querySelector("#modal-body");
const modalActions = document.querySelector("#modal-actions");

const bootstrapBrowse = window.__VIMITSU_BOOTSTRAP__;

let browserState = {
  currentPath: null,
  rootPath: null,
  canGoUp: false,
  parentPath: null,
  entries: [],
};

function qs(selector) {
  return document.querySelector(selector);
}

async function postJson(url, payload) {
  const response = await fetch(url, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
  });

  const data = await response.json();
  if (!response.ok || data.ok === false) {
    throw new Error(data.error || "Request failed");
  }
  return data;
}

document.querySelector('[data-action="browse-refresh"]').addEventListener("click", async () => {
  await loadBrowser(browserState.currentPath);
});

document.querySelector('[data-action="modal-close"]').addEventListener("click", () => {
  closeModal();
});

modal.addEventListener("click", (event) => {
  if (event.target === modal) {
    closeModal();
  }
});

modal.addEventListener("close", () => {
  stopModalMedia();
});

async function loadBrowser(path) {
  try {
    const result = await postJson("/api/browse", { path: path || null });
    const data = result.data;
    browserState = {
      ...browserState,
      currentPath: data.current_path,
      rootPath: data.root_path,
      canGoUp: data.can_go_up,
      parentPath: data.parent_path,
      entries: data.entries || [],
    };
    renderBrowser();
  } catch (error) {
    openMessageModal("錯誤", "檔案瀏覽", error.message, true);
  }
}

function renderBrowser() {
  browserBody.innerHTML = "";

  browserBody.appendChild(createParentRow());

  if (!browserState.entries.length) {
    const row = document.createElement("tr");
    const cell = document.createElement("td");
    cell.colSpan = 4;
    cell.className = "browser-empty-cell";
    cell.textContent = "這裡沒有可顯示的檔案或目錄。";
    row.appendChild(cell);
    browserBody.appendChild(row);
    return;
  }

  browserState.entries.forEach((entry) => {
    const row = document.createElement("tr");
    row.className = entry.is_dir ? "is-dir is-clickable-row" : "is-file";

    const typeCell = document.createElement("td");
    typeCell.className = "browser-icon-cell";
    typeCell.textContent = entry.is_dir ? "📁" : "";

    const nameCell = document.createElement("td");
    if (entry.is_dir) {
      nameCell.textContent = entry.name;
      row.addEventListener("click", async () => {
        await loadBrowser(entry.path);
      });
    } else {
      nameCell.textContent = entry.name;
    }

    const sizeCell = document.createElement("td");
    sizeCell.className = "browser-size-cell";
    sizeCell.textContent = formatBytes(entry.size_bytes);

    const actionCell = document.createElement("td");
    const actionGroup = document.createElement("div");
    actionGroup.className = "browser-action-cell";

    if (entry.is_dir) {
      actionCell.textContent = "";
    } else {
      actionGroup.appendChild(
        createActionButton("加密", "action-pack", () => openPackModal(entry)),
      );
      if (canBrowserPreview(entry)) {
        actionGroup.appendChild(
          createActionButton("預覽", "ghost action-preview", () => openBrowserPreviewModal(entry)),
        );
      }
      actionGroup.appendChild(
        createActionButton("檢測", "ghost", () => openDetectModal(entry)),
      );
      actionGroup.appendChild(
        createActionButton("解密", "ghost", () => openUnpackModal(entry)),
      );
      actionCell.appendChild(actionGroup);
    }

    row.append(typeCell, nameCell, sizeCell, actionCell);
    browserBody.appendChild(row);
  });
}

function createActionButton(label, className, onClick) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = className ? `browser-action ${className}` : "browser-action";
  button.textContent = label;
  button.addEventListener("click", onClick);
  return button;
}

function canBrowserPreview(entry) {
  const lower = entry.name.toLowerCase();
  return lower.endsWith(".wav") || lower.endsWith(".mp4");
}

function createParentRow() {
  const row = document.createElement("tr");
  row.className = "is-parent";

  const typeCell = document.createElement("td");
  typeCell.className = "browser-icon-cell";
  typeCell.textContent = "📁";

  const nameCell = document.createElement("td");
  nameCell.textContent = "（回上層）";

  const sizeCell = document.createElement("td");
  sizeCell.className = "browser-size-cell";
  sizeCell.textContent = "";

  const actionCell = document.createElement("td");
  actionCell.textContent = "";

  if (browserState.canGoUp && browserState.parentPath) {
    row.classList.add("is-clickable-row");
    row.addEventListener("click", async () => {
      await loadBrowser(browserState.parentPath);
    });
  } else {
    row.classList.add("is-disabled-row");
  }

  row.append(typeCell, nameCell, sizeCell, actionCell);
  return row;
}

function formatBytes(value) {
  if (value === null || value === undefined) {
    return "";
  }

  const units = ["B", "KiB", "MiB", "GiB"];
  let size = value;
  let unitIndex = 0;

  while (size >= 1024 && unitIndex < units.length - 1) {
    size /= 1024;
    unitIndex += 1;
  }

  if (unitIndex === 0) {
    return `${size} ${units[unitIndex]}`;
  }

  return `${size.toFixed(size >= 100 ? 0 : size >= 10 ? 1 : 2)} ${units[unitIndex]}`;
}

function openPackModal(entry) {
  const input = document.createElement("input");
  input.type = "password";
  input.placeholder = "可留空";
  input.autocomplete = "off";

  const hint = document.createElement("p");
  hint.className = "modal-hint";
  hint.textContent = `輸出檔會自動命名為 ${deriveEncryptedName(entry.name)}`;

  openFormModal({
    label: "PACK",
    title: "加密檔案",
    path: entry.path,
    bodyNodes: [hint, createLabeledField("加密密碼", input)],
    confirmText: "開始加密",
    onConfirm: async () => {
      const result = await postJson("/api/pack-quick", {
        input_path: entry.path,
        password: input.value,
      });
      await loadBrowser(browserState.currentPath);
      openSuccessModal("加密完成", entry.path, [
        ["輸入檔", result.data.input_path],
        ["輸出檔", result.data.output_path],
      ]);
    },
  });
}

function openUnpackModal(entry) {
  const input = document.createElement("input");
  input.type = "password";
  input.placeholder = "可留空";
  input.autocomplete = "off";

  const hint = document.createElement("p");
  hint.className = "modal-hint";
  hint.textContent = "輸出檔會自動套用原始副檔名，並加上 _decrypted 尾綴。";

  openFormModal({
    label: "UNPACK",
    title: "解密檔案",
    path: entry.path,
    bodyNodes: [hint, createLabeledField("解密密碼", input)],
    confirmText: "開始解密",
    onConfirm: async () => {
      const result = await postJson("/api/unpack-quick", {
        input_path: entry.path,
        password: input.value,
      });
      await loadBrowser(browserState.currentPath);
      openSuccessModal("解密完成", entry.path, [
        ["輸入檔", result.data.input_path],
        ["輸出檔", result.data.output_path],
        ["原始檔名", result.data.original_name || "(未知)"],
      ]);
    },
  });
}

async function openDetectModal(entry) {
  try {
    const result = await postJson("/api/detect", {
      input_path: entry.path,
    });
    const status = document.createElement("p");
    status.className = result.data.is_vimitsu
      ? "detect-status is-vimitsu"
      : "detect-status not-vimitsu";
    status.textContent = result.data.is_vimitsu
      ? "這是 Vimitsu 加密檔案"
      : "這不是 Vimitsu 加密檔案";

    openTableModal("DETECT", "檢測結果", entry.path, formatDetectRows(result.data), [status]);
  } catch (error) {
    openMessageModal("錯誤", "檢測失敗", error.message, true);
  }
}

function openBrowserPreviewModal(entry) {
  prepareModal("PREVIEW", "瀏覽器預覽", entry.path);

  const lower = entry.name.toLowerCase();
  const media = document.createElement(lower.endsWith(".wav") ? "audio" : "video");
  media.className = "modal-media";
  media.controls = true;
  media.preload = "metadata";
  if (media.tagName === "VIDEO") {
    media.playsInline = true;
  }
  media.src = `/api/media?path=${encodeURIComponent(entry.path)}`;

  modalBody.appendChild(media);
  modalActions.append(createModalButton("關閉", "ghost", () => modal.close()));
  showModal();
}

function openFormModal({ label, title, path, bodyNodes, confirmText, onConfirm }) {
  prepareModal(label, title, path);
  bodyNodes.forEach((node) => modalBody.appendChild(node));

  const cancelButton = createModalButton("取消", "ghost", closeModal);
  const confirmButton = createModalButton(confirmText, "", async () => {
    confirmButton.disabled = true;
    try {
      await onConfirm();
    } catch (error) {
      openMessageModal("錯誤", title, error.message, true);
    } finally {
      confirmButton.disabled = false;
    }
  });

  modalActions.append(cancelButton, confirmButton);
  showModal();
}

function openTableModal(label, title, path, rows, extraNodes = []) {
  prepareModal(label, title, path);
  extraNodes.forEach((node) => modalBody.appendChild(node));
  modalBody.appendChild(createInfoTable(rows));
  modalActions.append(createModalButton("關閉", "ghost", closeModal));
  showModal();
}

function openSuccessModal(title, path, rows) {
  openTableModal("DONE", title, path, rows);
}

function openMessageModal(label, title, message, isError = false) {
  prepareModal(label, title, "");
  const paragraph = document.createElement("p");
  paragraph.className = isError ? "modal-error" : "modal-hint";
  paragraph.textContent = message;
  modalBody.appendChild(paragraph);
  modalActions.append(createModalButton("關閉", "ghost", closeModal));
  showModal();
}

function prepareModal(label, title, path) {
  modalLabel.textContent = label;
  modalTitle.textContent = title;
  modalPath.textContent = path || "";
  modalBody.innerHTML = "";
  modalActions.innerHTML = "";
}

function showModal() {
  if (!modal.open) {
    modal.showModal();
  }
}

function closeModal() {
  if (modal.open) {
    modal.close();
  }
}

function stopModalMedia() {
  modalBody.querySelectorAll("audio, video").forEach((media) => {
    media.pause();
    media.removeAttribute("src");
    media.load();
  });
}

function createLabeledField(label, input) {
  const wrapper = document.createElement("label");
  wrapper.className = "modal-field";
  const text = document.createElement("span");
  text.textContent = label;
  wrapper.append(text, input);
  return wrapper;
}

function createModalButton(label, className, onClick) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = className;
  button.textContent = label;
  button.addEventListener("click", onClick);
  return button;
}

function createInfoTable(rows) {
  const table = document.createElement("table");
  table.className = "modal-table";

  rows.forEach(([key, value]) => {
    const row = document.createElement("tr");
    const keyCell = document.createElement("th");
    const valueCell = document.createElement("td");
    keyCell.textContent = key;
    valueCell.textContent = stringifyValue(value);
    row.append(keyCell, valueCell);
    table.appendChild(row);
  });

  return table;
}

function formatDetectRows(data) {
  const labels = {
    input_path: "輸入路徑",
    is_vimitsu: "是否為 Vimitsu 封裝",
    product_magic: "產品識別",
    container_version: "容器版本",
    has_data_chunk: "是否有 data chunk",
    data_chunk_bytes: "data chunk 大小",
    audio_sample_rate: "音訊取樣率",
    audio_channels: "音訊聲道數",
    audio_bits_per_sample: "音訊位深",
    audio_seconds_hint: "表面音訊秒數",
    has_vsec_chunk: "是否有 vsec chunk",
    has_vdat_chunk: "是否有 vdat chunk",
  };

  return Object.entries(data).map(([key, value]) => [labels[key] || key, value]);
}

function stringifyValue(value) {
  if (typeof value === "boolean") {
    return value ? "是" : "否";
  }
  if (value === null || value === undefined || value === "") {
    return "-";
  }
  return String(value);
}

function deriveEncryptedName(fileName) {
  const dot = fileName.lastIndexOf(".");
  const stem = dot > 0 ? fileName.slice(0, dot) : fileName;
  return `${stem}_encrypted.wav`;
}

if (bootstrapBrowse && typeof bootstrapBrowse === "object") {
  browserState = {
    ...browserState,
    currentPath: bootstrapBrowse.current_path,
    rootPath: bootstrapBrowse.root_path,
    canGoUp: bootstrapBrowse.can_go_up,
    parentPath: bootstrapBrowse.parent_path,
    entries: bootstrapBrowse.entries || [],
  };
  renderBrowser();
} else {
  loadBrowser(null);
}
