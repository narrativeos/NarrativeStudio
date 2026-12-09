/**
 * 设置页表单的校验——纯函数，先于请求发生。
 *
 * 后端 save_config 只管存储不裁内容（那是 require_config 在运行时的
 * 事），所以「端点写没写对」这句话必须在表单里说：客户端是拿着端点
 * 直接 POST 的，路径尾巴 `/chat/completions` 少一截，要到 AI 跑起来
 * 才发现，代价是一次 400 和一轮解释。
 */
export interface LlmFormErrors {
  endpoint?: string;
  model?: string;
}

export function validateLlmForm(endpoint: string, model: string): LlmFormErrors {
  const errors: LlmFormErrors = {};
  const ep = endpoint.trim();
  const md = model.trim();
  if (ep === "") {
    errors.endpoint = "端点不能为空";
  } else if (!ep.endsWith("/chat/completions")) {
    errors.endpoint = "端点必须以 /chat/completions 结尾——客户端拿它直接 POST";
  }
  if (md === "") {
    errors.model = "模型名不能为空";
  }
  return errors;
}

/**
 * 后端的原话归位到字段：哪根字段的责任，错误就出现在哪根字段下面。
 * 对不上任何字段的错误不丢——留在横幅里。
 */
export function mapBackendError(message: string): { field?: keyof LlmFormErrors; banner: string } {
  if (message.includes("端点")) return { field: "endpoint", banner: message };
  if (message.includes("模型")) return { field: "model", banner: message };
  return { banner: message };
}