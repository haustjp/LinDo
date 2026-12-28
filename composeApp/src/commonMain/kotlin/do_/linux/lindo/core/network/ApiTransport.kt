package do_.linux.lindo.core.network

import io.ktor.client.HttpClient
import io.ktor.client.request.header
import io.ktor.client.request.request
import io.ktor.client.request.setBody
import io.ktor.client.request.forms.FormDataContent
import io.ktor.client.statement.HttpResponse
import io.ktor.http.ContentType
import io.ktor.http.HttpMethod
import io.ktor.http.Parameters
import io.ktor.http.content.TextContent

/** Rails arrays use repeated [] keys; timings[123] remains an indexed object. */
fun formEntries(values: Map<String, String>): List<Pair<String, String>> = values.map { (key, value) ->
    key.replace(Regex("^(tags|options|post_ids)\\[\\d+]$"), "$1[]") to value
}

internal suspend fun executeApiRequest(
    client: HttpClient,
    url: String,
    method: String,
    formParams: Map<String, String>?,
    headers: Map<String, String>
): HttpResponse = client.request(url) {
    this.method = HttpMethod.parse(method.uppercase())
    val rawJson = if (formParams != null && formParams.size == 1) formParams["__lindo_json_body__"] else null
    headers.forEach { (key, value) ->
        if (rawJson == null || !key.equals("Content-Type", ignoreCase = true)) {
            header(key, value)
        }
    }
    if (formParams != null) {
        if (rawJson != null) {
            setBody(TextContent(rawJson, ContentType.Application.Json))
        } else {
            setBody(FormDataContent(Parameters.build {
                formEntries(formParams).forEach { (key, value) -> append(key, value) }
            }))
        }
    }
}
