using System;
using System.Diagnostics;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;

namespace Pwrs.Signing
{
    /// <summary>
    /// An Azure Artifact Signing certificate profile, reached through the
    /// service's REST API: the profile's current certificate chain, and
    /// signatures made in the service's HSM over the digests sent to it.
    /// </summary>
    internal sealed class ArtifactSigning
    {
        const string ApiVersion = "2022-06-15-preview";

        /// <summary>The scope a token for the service is issued for.</summary>
        const string Scope = "https://codesigning.azure.net/.default";

        static readonly HttpClient Http = new HttpClient();

        readonly string _profileUrl;
        readonly string _token;

        /// <summary>The profile, as a message names it.</summary>
        internal string What { get; }

        /// <summary>
        /// The profile <paramref name="profile"/> of the account
        /// <paramref name="account"/> at <paramref name="endpoint"/>,
        /// reached with <paramref name="token"/>, or with a token from the
        /// Azure CLI's sign-in when it is null.
        /// </summary>
        internal ArtifactSigning(string endpoint, string account, string profile, string? token)
        {
            _profileUrl = $"{endpoint.TrimEnd('/')}/codesigningaccounts/{Uri.EscapeDataString(account)}/certificateprofiles/{Uri.EscapeDataString(profile)}";
            What = $"the Artifact Signing profile {profile} of the account {account} at {endpoint}";
            _token = token ?? AzureCliToken();
        }

        /// <summary>The profile's current certificate and the chain above it.</summary>
        internal X509Certificate2Collection Chain()
        {
            using var request = Request(HttpMethod.Get, "sign/certchain");
            request.Headers.Accept.ParseAdd("application/x-x509-ca-cert");
            request.Headers.Accept.ParseAdd("application/json");
            using var response = Send(request, "fetch the certificate chain of");
            return Key.Certificates(Body(response), $"the certificate chain of {What}");
        }

        /// <summary>
        /// The service's signature over <paramref name="digest"/>, a
        /// <paramref name="hash"/> digest, made with the profile's ECDSA key
        /// when <paramref name="ec"/> and its RSA key otherwise, and the
        /// certificates the service says it signed with.
        /// </summary>
        internal (byte[] Signature, X509Certificate2Collection Certificates) Sign(byte[] digest, HashAlgorithmName hash, bool ec)
        {
            string bits = hash.Name switch
            {
                "SHA256" => "256",
                "SHA384" => "384",
                "SHA512" => "512",
                _ => throw new SigningException($"{What} signs SHA-256, SHA-384 and SHA-512 digests, not {hash.Name}"),
            };
            string body = JsonSerializer.Serialize(new { signatureAlgorithm = (ec ? "ES" : "RS") + bits, digest = Convert.ToBase64String(digest) });
            using var start = Request(HttpMethod.Post, "sign");
            start.Content = new StringContent(body, Encoding.UTF8, "application/json");
            var (doc, wait) = Json(start, "ask for a signature from");
            try
            {
                string? status = Text(doc.RootElement, "status");
                while (Is(status, "InProgress") || Is(status, "Running"))
                {
                    string operation = Text(doc.RootElement, "operationId")
                        ?? throw new SigningException($"{What} answered {status} for a signature and named no operation to follow");
                    Thread.Sleep(wait);
                    doc.Dispose();
                    using var poll = Request(HttpMethod.Get, $"sign/{Uri.EscapeDataString(operation)}");
                    (doc, wait) = Json(poll, "follow a signature from");
                    status = Text(doc.RootElement, "status");
                }
                if (!Is(status, "Succeeded"))
                {
                    throw new SigningException($"{What} answered {status ?? "with no status"} for a signature");
                }
                byte[] signature = Bytes(doc.RootElement, "signature");
                byte[] certificate = Bytes(doc.RootElement, "signingCertificate");
                return (signature, Key.Certificates(certificate, $"the certificate {What} signed with"));
            }
            finally
            {
                doc.Dispose();
            }
        }

        static bool Is(string? status, string value) => string.Equals(status, value, StringComparison.OrdinalIgnoreCase);

        static string? Text(JsonElement e, string name) =>
            e.ValueKind == JsonValueKind.Object && e.TryGetProperty(name, out var v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;

        byte[] Bytes(JsonElement e, string name)
        {
            string text = Text(e, name) ?? throw new SigningException($"{What} answered Succeeded for a signature and gave no {name}");
            try
            {
                return Convert.FromBase64String(text);
            }
            catch (FormatException)
            {
                throw new SigningException($"{What} gave a {name} that is not base64");
            }
        }

        HttpRequestMessage Request(HttpMethod method, string path)
        {
            var request = new HttpRequestMessage(method, $"{_profileUrl}/{path}?api-version={ApiVersion}");
            request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", _token);
            return request;
        }

        /// <summary>
        /// The JSON the service answers <paramref name="request"/> with, and
        /// how long it asks to be left before it is asked again.
        /// </summary>
        (JsonDocument Doc, TimeSpan Wait) Json(HttpRequestMessage request, string doing)
        {
            using var response = Send(request, doing);
            TimeSpan wait = response.Headers.RetryAfter?.Delta ?? TimeSpan.FromSeconds(1);
            byte[] body = Body(response);
            try
            {
                return (JsonDocument.Parse(body), wait);
            }
            catch (JsonException e)
            {
                throw new SigningException($"cannot {doing} {What}: its answer is not JSON ({e.Message})");
            }
        }

        /// <summary>
        /// The service's answer to <paramref name="request"/>; a refusal
        /// becomes a SigningException naming what to put right.
        /// </summary>
        HttpResponseMessage Send(HttpRequestMessage request, string doing)
        {
            HttpResponseMessage response;
            try
            {
                response = Http.SendAsync(request).GetAwaiter().GetResult();
            }
            catch (HttpRequestException e)
            {
                throw new SigningException($"cannot {doing} {What}: {e.Message}");
            }
            catch (TaskCanceledException)
            {
                throw new SigningException($"cannot {doing} {What}: it did not answer within {Http.Timeout.TotalSeconds:0} seconds");
            }
            if (response.IsSuccessStatusCode) return response;
            int code = (int)response.StatusCode;
            string reason = response.ReasonPhrase ?? "";
            string detail = Encoding.UTF8.GetString(Body(response)).Trim();
            response.Dispose();
            string why = code switch
            {
                401 => "the service refused the token (401); sign in again with az login, or set the variable password-env names to a current access token",
                403 => "the service refused the request (403); the identity signing needs the Artifact Signing Certificate Profile Signer role on the account, and the profile must exist",
                404 => "the service has no such account or profile (404); the endpoint must be the account's region, and the account and profile names must match",
                _ => $"the service answered {code} {reason}",
            };
            throw new SigningException($"cannot {doing} {What}: {why}{(detail.Length > 0 ? ": " + detail : "")}");
        }

        static byte[] Body(HttpResponseMessage response) => response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult();

        /// <summary>A token for the service from the Azure CLI's sign-in.</summary>
        static string AzureCliToken()
        {
            var start = new ProcessStartInfo(OperatingSystem.IsWindows() ? "cmd.exe" : "az")
            {
                UseShellExecute = false,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
            };
            if (OperatingSystem.IsWindows())
            {
                foreach (string a in new[] { "/d", "/c", "az" }) start.ArgumentList.Add(a);
            }
            foreach (string a in new[] { "account", "get-access-token", "--scope", Scope, "--query", "accessToken", "--output", "tsv" }) start.ArgumentList.Add(a);
            string output, error;
            int exit;
            try
            {
                using var p = Process.Start(start) ?? throw new SigningException("artifact-signing takes its token from the Azure CLI, and az did not start");
                var errorRead = p.StandardError.ReadToEndAsync();
                output = p.StandardOutput.ReadToEnd();
                error = errorRead.GetAwaiter().GetResult();
                p.WaitForExit();
                exit = p.ExitCode;
            }
            catch (System.ComponentModel.Win32Exception e)
            {
                throw new SigningException($"artifact-signing takes its token from the Azure CLI, and az cannot be started: {e.Message}. Install it and sign in with az login, or set password-env to the name of a variable holding an access token");
            }
            string token = output.Trim();
            if (exit != 0 || token.Length == 0)
            {
                throw new SigningException(
                    $"artifact-signing takes its token from the Azure CLI, and az account get-access-token exited with {exit}{(error.Trim().Length > 0 ? ": " + error.Trim() : "")}. Sign in with az login, or set password-env to the name of a variable holding an access token");
            }
            return token;
        }
    }
}
