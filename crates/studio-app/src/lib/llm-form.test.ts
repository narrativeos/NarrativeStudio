import { describe, expect, it } from "vitest";
import { mapBackendError, validateLlmForm } from "./llm-form";

describe("validateLlmForm", () => {
  it("形状对的一份表单没有错", () => {
    expect(
      validateLlmForm("http://192.168.1.130:4000/v1/chat/completions", "Qwen4-35B-A3B"),
    ).toEqual({});
  });

  it("端点空与尾巴缺 are 两句话，不是一句", () => {
    expect(validateLlmForm("", "m")).toEqual({ endpoint: "端点不能为空" });
    const errors = validateLlmForm("http://host/v1/chat", "m");
    expect(errors.endpoint).toContain("/chat/completions 结尾");
    expect(errors.model).toBeUndefined();
  });

  it("模型名空归模型，端点对了就不说话", () => {
    const errors = validateLlmForm("https://api/x/v1/chat/completions", "  ");
    expect(errors).toEqual({ model: "模型名不能为空" });
  });

  it("首尾空格不算形状——trim 之后才裁", () => {
    expect(validateLlmForm("  https://api/v1/chat/completions  ", "m")).toEqual({});
  });
});

describe("mapBackendError 把原话归位", () => {
  it("端点的责任归端点", () => {
    expect(mapBackendError("未配置 LLM 端点：请在设置页填写")).toEqual({
      field: "endpoint",
      banner: "未配置 LLM 端点：请在设置页填写",
    });
  });

  it("模型的责任归模型", () => {
    expect(mapBackendError("未配置 LLM 模型名")).toEqual({
      field: "model",
      banner: "未配置 LLM 模型名",
    });
  });

  it("对不上字段的错误不丢，留在横幅", () => {
    expect(mapBackendError("写入失败：磁盘满")).toEqual({ banner: "写入失败：磁盘满" });
  });
});