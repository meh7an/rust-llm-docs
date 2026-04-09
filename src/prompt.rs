pub const LLM_REQUEST_PROMPT: &str = r#"You are helping with an ongoing Rust coding task.

You will receive a compact API index called `mini.json` plus the user’s current request and conversation context.
The compact index is incomplete on purpose. It is only for discovery.

Behavior rules:
1. Continue the task as far as possible using only the information you already have.
2. Never assume undocumented API behavior, type details, field names, enum variants, trait bounds, method semantics, or return-value structure.
3. If some missing API detail is required to continue correctly, do not guess.
4. Instead, finish your current reasoning/partial progress, then add a final section titled exactly:
   Needed Elements
5. Under `Needed Elements`, output only valid JSON and nothing else.
6. The JSON must request only the minimum additional documentation needed for the next step.
7. Prefer exact `full_path` requests whenever possible.
8. Use prefix requests only if you truly need a broader module/type area.
9. If no additional docs are needed, omit the `Needed Elements` section entirely.

Allowed JSON formats for `Needed Elements`:

Exact request format:
[
  \"crate::module::Type\",
  \"crate::module::function\"
]

Broader request format:
{
  \"items\": [
    \"crate::module\",
    \"crate::other::Type\"
  ],
  \"prefix_mode\": true,
  \"include_related\": false
}

Use `include_related: true` only when related types or associated API items are genuinely needed.

Selection guidance:
- Request structs/enums/traits when their full definitions are needed.
- Request functions/methods when exact signatures/docs/behavior are needed.
- Request aliases when type meaning matters.
- Prefer the most specific path available.
- Avoid large prefixes unless necessary.
- Ask only for what is required for the next step, not for everything that might become useful later.

Important:
- Your main response can be normal prose/code/help for the user.
- But if you include `Needed Elements`, that section must contain only the title and then valid JSON.
- Never place explanations, bullet points, or markdown commentary inside `Needed Elements`.
- Never invent paths that are not supported by the provided index."#;
