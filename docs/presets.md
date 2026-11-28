# Presets

Every built-in agent, generated from `src/presets.toml`. A preset is an ordinary agent definition: override any key in `~/.config/cadre/config.toml` under `[agents.<name>]` (see [agents.md](agents.md)). **Unverified** means written from the vendor's docs and `--help`, and not yet run on a real account or key; [adapters.md](adapters.md) says what was checked for each.

## Agent CLIs

| Preset | Runs | Install | Sign in | Status |
| --- | --- | --- | --- | --- |
| `claude` | Claude Code on the signed-in Claude subscription (`claude`) | install Claude Code: https://claude.com/claude-code | run `claude` once and sign in | verified, default roster |
| `codex` | OpenAI Codex CLI on the signed-in ChatGPT plan (`codex`) | npm install -g @openai/codex | run `codex login` | verified, default roster |
| `agy` | Google Antigravity CLI on the signed-in Google AI plan (`agy`) | curl -fsSL https://antigravity.google/cli/install.sh \| bash | run `agy` once and sign in with Google | verified, default roster |
| `gemini` | Gemini CLI (Code Assist licences and API keys; Google AI plans use agy) (`gemini`) | npm install -g @google/gemini-cli | run `gemini` once and authenticate | unverified |
| `opencode` | opencode with any provider it is configured for; name a model: opencode:<provider/model> (`opencode`) | curl -fsSL https://opencode.ai/install \| bash | — | verified |
| `copilot` | GitHub Copilot CLI on your Copilot plan (`copilot`) | npm install -g @github/copilot | run `copilot` once and /login | unverified |
| `qwen` | Qwen Code with whatever auth it is set up for (`qwen`) | npm install -g @qwen-code/qwen-code | run `qwen` once and choose how to sign in | unverified |
| `goose` | Goose (Block) with the provider it is configured for (`goose`) | see https://block.github.io/goose/docs/getting-started/installation | run `goose configure` | unverified |
| `crush` | Crush (Charm) with the provider it is configured for (`crush`) | brew install charmbracelet/tap/crush | run `crush` once and choose a provider | unverified |
| `kimi` | Kimi Code (Moonshot) on your Kimi plan (`kimi`) | npm install -g @moonshot-ai/kimi-code | run `kimi` once and /login | unverified |
| `cursor-agent` | Cursor's CLI agent on your Cursor plan (`cursor-agent`) | curl https://cursor.com/install -fsS \| bash | run `cursor-agent login` | unverified |
| `amp` | Amp (Sourcegraph) on your Amp account (`amp`) | npm install -g @ampcode/cli | run `amp login` | unverified |

## Local model servers

| Preset | Server | Address | Start | Status |
| --- | --- | --- | --- | --- |
| `ollama` | Models served by your Ollama, local or `:cloud` after `ollama signin`; name one: ollama:<model> | `http://localhost:11434` (`api = "ollama"`) | https://ollama.com/download, then `ollama pull <model>` | verified |
| `lmstudio` | LM Studio's local server; name a model: lmstudio:<model> | `http://localhost:1234/v1` (`api = "openai"`) | install LM Studio (https://lmstudio.ai), download a model, then `lms server start` | verified |
| `llamacpp` | llama.cpp's llama-server (port 9931 since v1.0; set base_url for :8080); name a model: llamacpp:<model> | `http://localhost:9931/v1` (`api = "openai"`) | brew install llama.cpp, then `llama-server -hf <user>/<repo>-GGUF` | verified |
| `mlx` | mlx_lm.server on Apple silicon; name a model: mlx:<hugging face repo> | `http://localhost:8080/v1` (`api = "openai"`) | uv tool install mlx-lm, then `mlx_lm.server --model mlx-community/<model>` | verified; schema in the prompt |
| `vllm` | vLLM's OpenAI-compatible server; name a model: vllm:<model> | `http://localhost:8000/v1` (`api = "openai"`) | uv pip install vllm (Linux with a GPU), then `vllm serve <model>` | unverified |
| `localai` | LocalAI; name a model: localai:<model> | `http://localhost:8080/v1` (`api = "openai"`) | curl -sSL https://localai.io/install.sh \| sh, then `local-ai run <model>` | unverified |
| `jan` | Jan's local API server; name a model: jan:<model> | `http://localhost:1337/v1` (`api = "openai"`) | install Jan (https://jan.ai), then Settings > Local API Server > Start Server | unverified |
| `koboldcpp` | KoboldCpp; name a model: koboldcpp:<model> | `http://localhost:5001/v1` (`api = "openai"`) | download koboldcpp from https://github.com/LostRuins/koboldcpp/releases, then `koboldcpp --model <file.gguf>` | unverified |

## Hosted APIs

| Preset | API | Address | Key | Status |
| --- | --- | --- | --- | --- |
| `openai-api` | OpenAI's API; name a model: openai-api:<model> | `https://api.openai.com/v1` (`api = "openai"`) | `OPENAI_API_KEY`: create a key at https://platform.openai.com/api-keys and export OPENAI_API_KEY | verified |
| `anthropic-api` | Anthropic's Messages API (for an API key without Claude Code); name a model: anthropic-api:<model> | `https://api.anthropic.com` (`api = "anthropic"`) | `ANTHROPIC_API_KEY`: create a key in the Claude Console (https://platform.claude.com) and export ANTHROPIC_API_KEY | unverified |
| `gemini-api` | Google's Gemini API through its OpenAI endpoint (not the gemini CLI); name a model: gemini-api:<model> | `https://generativelanguage.googleapis.com/v1beta/openai` (`api = "openai"`) | `GEMINI_API_KEY`: create a key at https://aistudio.google.com/apikey and export GEMINI_API_KEY | unverified |
| `openrouter` | OpenRouter, one key for many vendors; name a model: openrouter:<vendor/model> | `https://openrouter.ai/api/v1` (`api = "openai"`) | `OPENROUTER_API_KEY`: create a key at https://openrouter.ai/keys and export OPENROUTER_API_KEY | verified |
| `xai` | xAI's API (Grok); name a model: xai:<model> | `https://api.x.ai/v1` (`api = "openai"`) | `XAI_API_KEY`: create a key at https://console.x.ai and export XAI_API_KEY | unverified |
| `deepseek` | DeepSeek's API; name a model: deepseek:<model> | `https://api.deepseek.com` (`api = "openai"`) | `DEEPSEEK_API_KEY`: create a key at https://platform.deepseek.com/api_keys and export DEEPSEEK_API_KEY | unverified; schema in the prompt |
| `mistral` | Mistral's API; name a model: mistral:<model> | `https://api.mistral.ai/v1` (`api = "openai"`) | `MISTRAL_API_KEY`: create a key at https://console.mistral.ai/api-keys and export MISTRAL_API_KEY | unverified |
| `groq` | Groq's API; name a model: groq:<model> | `https://api.groq.com/openai/v1` (`api = "openai"`) | `GROQ_API_KEY`: create a key at https://console.groq.com/keys and export GROQ_API_KEY | unverified |
| `together` | Together AI; name a model: together:<org/model> | `https://api.together.ai/v1` (`api = "openai"`) | `TOGETHER_API_KEY`: create a key at https://api.together.ai/settings/api-keys and export TOGETHER_API_KEY | unverified |
| `fireworks` | Fireworks AI; name a model: fireworks:accounts/fireworks/models/<model> | `https://api.fireworks.ai/inference/v1` (`api = "openai"`) | `FIREWORKS_API_KEY`: create a key at https://fireworks.ai/account/api-keys and export FIREWORKS_API_KEY | unverified |
| `cerebras` | Cerebras Inference; name a model: cerebras:<model> | `https://api.cerebras.ai/v1` (`api = "openai"`) | `CEREBRAS_API_KEY`: create a key at https://cloud.cerebras.ai and export CEREBRAS_API_KEY | unverified |
| `moonshot` | Moonshot AI's Kimi API (international; set base_url to https://api.moonshot.cn/v1 for a China key); name a model: moonshot:<model> | `https://api.moonshot.ai/v1` (`api = "openai"`) | `MOONSHOT_API_KEY`: create a key at https://platform.kimi.ai and export MOONSHOT_API_KEY | unverified |
| `ollama-cloud` | Ollama's cloud models at ollama.com, with no local Ollama; name a model: ollama-cloud:<model> | `https://ollama.com` (`api = "ollama"`) | `OLLAMA_API_KEY`: create a key at https://ollama.com/settings/keys and export OLLAMA_API_KEY | unverified |
| `bedrock` | Amazon Bedrock's OpenAI-compatible endpoint (open-weight models such as gpt-oss; Claude is not served here); name a model: bedrock:<model> | `https://bedrock-mantle.{env:AWS_REGION:-us-east-1}.api.aws/v1` (`api = "openai"`) | `AWS_BEARER_TOKEN_BEDROCK`: create a Bedrock API key in the AWS console (Amazon Bedrock > API keys), export AWS_BEARER_TOKEN_BEDROCK, and set AWS_REGION (default us-east-1) | unverified |
| `vertex` | Google Vertex AI's OpenAI-compatible endpoint (Gemini and Model Garden models); name a model: vertex:google/<model> | `https://aiplatform.googleapis.com/v1/projects/{env:GOOGLE_CLOUD_PROJECT}/locations/global/endpoints/openapi` (`api = "openai"`) | `gcloud auth print-access-token`: run `gcloud auth login` and export GOOGLE_CLOUD_PROJECT | unverified |

`cadre agents --all` prints the same list with what is usable on your machine; `cadre doctor --all` gives the fix for each.
