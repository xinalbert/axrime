# Windows TSF 的输入范围与学习

## 应用省略输入范围

`ITfContext::GetAppProperty` 在应用未提供输入范围时可返回 `S_FALSE` 和空指针。`windows` 的返回值封装会尝试把空指针转换成接口，使属性缺失变成 `Err`。AxRime 先读原始 HRESULT，将 `S_FALSE` 和表示未实现的 `E_NOTIMPL` 按缺少输入范围处理。其余查询错误暂停使用个人词库和学习，避免把未确认的输入环境当作普通输入框。密码、PIN 和私密范围由可用的属性值识别。[TSF 属性接口](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontext-getappproperty)

## 编辑会话的结果

`ITfContext::RequestEditSession` 有调用 HRESULT 和 `phrSession` 两个结果。同步回调成功写入并结束预编辑后，AxRime 仍须确认两者成功，才保存选词反馈。受控 COM 客户端在回调执行之后把 `phrSession` 改为失败，词频数据库保持未创建。同一客户端分别返回 `S_FALSE` 或 `E_NOTIMPL` 后，`ni → 2 → ni → Space` 和 `nihao → 第二页 → 1 → Space` 仍可学习。[编辑会话接口](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontext-requesteditsession) · [回放](../windows.md#个人词库和学习)
