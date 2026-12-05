#include <errno.h>
#include <netdb.h>
#include <poll.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

#include <psa/crypto.h>
#include <mbedtls/error.h>
#include <mbedtls/ssl.h>
#include <mbedtls/x509_crt.h>

static void die(const char *fmt, ...)
{
	va_list ap;
	fputs("tls-connect: ", stderr);
	va_start(ap, fmt);
	vfprintf(stderr, fmt, ap);
	va_end(ap);
	fputc('\n', stderr);
	exit(1);
}

static void split_hostport(const char *in, char **host, char **port)
{
	char *s = strdup(in), *p;
	if (!s)
		die("out of memory");
	if (s[0] == '[') {
		p = strchr(s, ']');
		if (!p || p[1] != ':' || !p[2])
			die("bad address %s", in);
		*p = 0;
		*host = s + 1;
		*port = p + 2;
		return;
	}
	p = strrchr(s, ':');
	if (!p || p == s || !p[1])
		die("bad address %s (expected HOST:PORT)", in);
	*p = 0;
	*host = s;
	*port = p + 1;
}

static int dial(const char *hostport)
{
	char *host, *port;
	struct addrinfo hints, *res, *ai;
	int fd = -1, rc;

	split_hostport(hostport, &host, &port);
	memset(&hints, 0, sizeof hints);
	hints.ai_socktype = SOCK_STREAM;
	rc = getaddrinfo(host, port, &hints, &res);
	if (rc)
		die("cannot resolve %s: %s", host, gai_strerror(rc));
	for (ai = res; ai; ai = ai->ai_next) {
		fd = socket(ai->ai_family, ai->ai_socktype | SOCK_CLOEXEC, ai->ai_protocol);
		if (fd < 0)
			continue;
		if (connect(fd, ai->ai_addr, ai->ai_addrlen) == 0)
			break;
		close(fd);
		fd = -1;
	}
	freeaddrinfo(res);
	if (fd < 0)
		die("cannot connect to %s: %s", hostport, strerror(errno));
	return fd;
}

static int write_all(int fd, const unsigned char *p, size_t n)
{
	while (n) {
		ssize_t w = write(fd, p, n);
		if (w < 0) {
			if (errno == EINTR)
				continue;
			return -1;
		}
		p += w;
		n -= (size_t)w;
	}
	return 0;
}

static void proxy_connect(int fd, const char *target)
{
	char req[1100], resp[8192];
	size_t got = 0;
	int n;

	if (strlen(target) > 512)
		die("target name too long");
	n = snprintf(req, sizeof req, "CONNECT %s HTTP/1.1\r\nHost: %s\r\n\r\n", target, target);
	if (write_all(fd, (const unsigned char *)req, (size_t)n))
		die("cannot send the CONNECT request: %s", strerror(errno));
	for (;;) {
		ssize_t r;
		if (got == sizeof resp - 1)
			die("proxy response header too long");
		r = read(fd, resp + got, 1);
		if (r < 0 && errno == EINTR)
			continue;
		if (r <= 0)
			die("proxy closed the connection");
		got++;
		if (got >= 4 && !memcmp(resp + got - 4, "\r\n\r\n", 4))
			break;
	}
	resp[got] = 0;
	if (strncmp(resp, "HTTP/1.", 7) || got < 12 || resp[8] != ' ' || resp[9] != '2')
		die("proxy refused the tunnel: %.*s", (int)strcspn(resp, "\r\n"), resp);
}

static int bio_send(void *ctx, const unsigned char *buf, size_t len)
{
	int fd = *(int *)ctx;
	ssize_t n;
	do
		n = send(fd, buf, len, MSG_NOSIGNAL);
	while (n < 0 && errno == EINTR);
	return n < 0 ? MBEDTLS_ERR_SSL_INTERNAL_ERROR : (int)n;
}

static int bio_recv(void *ctx, unsigned char *buf, size_t len)
{
	int fd = *(int *)ctx;
	ssize_t n;
	do
		n = recv(fd, buf, len, 0);
	while (n < 0 && errno == EINTR);
	return n < 0 ? MBEDTLS_ERR_SSL_INTERNAL_ERROR : (int)n;
}

static void tls_die(mbedtls_ssl_context *ssl, int verify, int ret)
{
	char why[512];
	uint32_t flags = verify ? mbedtls_ssl_get_verify_result(ssl) : 0;
	if (flags && flags != (uint32_t)-1) {
		mbedtls_x509_crt_verify_info(why, sizeof why, "", flags);
		why[strcspn(why, "\n")] = 0;
		die("certificate rejected: %s", why);
	}
	mbedtls_strerror(ret, why, sizeof why);
	die("TLS handshake failed: %s", why);
}

int main(int argc, char **argv)
{
	const char *target = NULL, *proxy = NULL, *sni = NULL, *cafile = NULL, *vname = NULL;
	int verify = 0, fd, ret, status = 0, in_open = 1, i;
	mbedtls_ssl_context ssl;
	mbedtls_ssl_config conf;
	mbedtls_x509_crt ca;
	struct pollfd pfd[2];
	unsigned char buf[16384];

	for (i = 1; i < argc; i++) {
		const char *a = argv[i];
		if (!strcmp(a, "s_client") || !strcmp(a, "-quiet"))
			continue;
		if (!strcmp(a, "-verify_return_error")) {
			verify = 1;
			continue;
		}
		if (i + 1 >= argc)
			die("%s needs a value", a);
		if (!strcmp(a, "-connect"))
			target = argv[++i];
		else if (!strcmp(a, "-proxy"))
			proxy = argv[++i];
		else if (!strcmp(a, "-servername"))
			sni = argv[++i];
		else if (!strcmp(a, "-CAfile"))
			cafile = argv[++i];
		else if (!strcmp(a, "-verify_hostname") || !strcmp(a, "-verify_ip"))
			vname = argv[++i];
		else if (!strcmp(a, "-verify"))
			i++;
		else
			die("unknown option %s", a);
	}
	if (!target)
		die("usage: tls-connect -connect HOST:PORT [-proxy HOST:PORT] [-servername NAME] "
		    "[-verify_return_error -verify_hostname NAME|-verify_ip ADDR] [-CAfile FILE]");
	if (verify && !vname)
		die("-verify_return_error needs -verify_hostname or -verify_ip");
	if (!cafile)
		cafile = getenv("SSL_CERT_FILE");
	if (!cafile)
		cafile = "/etc/ssl/certs/ca-certificates.crt";
	signal(SIGPIPE, SIG_IGN);

	if (psa_crypto_init() != PSA_SUCCESS)
		die("cannot initialise the crypto library");
	mbedtls_ssl_init(&ssl);
	mbedtls_ssl_config_init(&conf);
	mbedtls_x509_crt_init(&ca);
	static const uint16_t groups[] = {
#ifdef MBEDTLS_SSL_IANA_TLS_GROUP_X25519
		MBEDTLS_SSL_IANA_TLS_GROUP_X25519,
#endif
#ifdef MBEDTLS_SSL_IANA_TLS_GROUP_SECP384R1
		MBEDTLS_SSL_IANA_TLS_GROUP_SECP384R1,
#endif
#ifdef MBEDTLS_SSL_IANA_TLS_GROUP_SECP256R1
		MBEDTLS_SSL_IANA_TLS_GROUP_SECP256R1,
#endif
#ifdef MBEDTLS_SSL_IANA_TLS_GROUP_X448
		MBEDTLS_SSL_IANA_TLS_GROUP_X448,
#endif
#ifdef MBEDTLS_SSL_IANA_TLS_GROUP_SECP521R1
		MBEDTLS_SSL_IANA_TLS_GROUP_SECP521R1,
#endif
#ifdef MBEDTLS_SSL_IANA_TLS_GROUP_FFDHE3072
		MBEDTLS_SSL_IANA_TLS_GROUP_FFDHE3072,
#endif
#ifdef MBEDTLS_SSL_IANA_TLS_GROUP_FFDHE2048
		MBEDTLS_SSL_IANA_TLS_GROUP_FFDHE2048,
#endif
		MBEDTLS_SSL_IANA_TLS_GROUP_NONE
	};
	static const int ciphersuites[] = {
#ifdef MBEDTLS_TLS1_3_AES_256_GCM_SHA384
		MBEDTLS_TLS1_3_AES_256_GCM_SHA384,
#endif
#ifdef MBEDTLS_TLS1_3_CHACHA20_POLY1305_SHA256
		MBEDTLS_TLS1_3_CHACHA20_POLY1305_SHA256,
#endif
#ifdef MBEDTLS_TLS1_3_AES_128_GCM_SHA256
		MBEDTLS_TLS1_3_AES_128_GCM_SHA256,
#endif
#ifdef MBEDTLS_TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384
		MBEDTLS_TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
#endif
#ifdef MBEDTLS_TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384
		MBEDTLS_TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
#endif
#ifdef MBEDTLS_TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256
		MBEDTLS_TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256,
#endif
#ifdef MBEDTLS_TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256
		MBEDTLS_TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256,
#endif
#ifdef MBEDTLS_TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256
		MBEDTLS_TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
#endif
#ifdef MBEDTLS_TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256
		MBEDTLS_TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
#endif
#ifdef MBEDTLS_TLS_DHE_RSA_WITH_AES_256_GCM_SHA384
		MBEDTLS_TLS_DHE_RSA_WITH_AES_256_GCM_SHA384,
#endif
#ifdef MBEDTLS_TLS_DHE_RSA_WITH_CHACHA20_POLY1305_SHA256
		MBEDTLS_TLS_DHE_RSA_WITH_CHACHA20_POLY1305_SHA256,
#endif
#ifdef MBEDTLS_TLS_DHE_RSA_WITH_AES_128_GCM_SHA256
		MBEDTLS_TLS_DHE_RSA_WITH_AES_128_GCM_SHA256,
#endif
		0
	};

	if (mbedtls_ssl_config_defaults(&conf, MBEDTLS_SSL_IS_CLIENT, MBEDTLS_SSL_TRANSPORT_STREAM,
					MBEDTLS_SSL_PRESET_DEFAULT))
		die("cannot set up TLS");
	mbedtls_ssl_conf_min_tls_version(&conf, MBEDTLS_SSL_VERSION_TLS1_2);
	mbedtls_ssl_conf_groups(&conf, groups);
	mbedtls_ssl_conf_ciphersuites(&conf, ciphersuites);
	if (verify) {
		if (mbedtls_x509_crt_parse_file(&ca, cafile) < 0 || ca.raw.len == 0)
			die("cannot read the CA bundle %s", cafile);
		mbedtls_ssl_conf_ca_chain(&conf, &ca, NULL);
		mbedtls_ssl_conf_authmode(&conf, MBEDTLS_SSL_VERIFY_REQUIRED);
	} else {
		mbedtls_ssl_conf_authmode(&conf, MBEDTLS_SSL_VERIFY_NONE);
	}
	if (mbedtls_ssl_setup(&ssl, &conf))
		die("cannot set up TLS");
	if (mbedtls_ssl_set_hostname(&ssl, verify ? vname : sni))
		die("bad host name");

	fd = dial(proxy ? proxy : target);
	if (proxy)
		proxy_connect(fd, target);
	mbedtls_ssl_set_bio(&ssl, &fd, bio_send, bio_recv, NULL);
	while ((ret = mbedtls_ssl_handshake(&ssl)) != 0)
		if (ret != MBEDTLS_ERR_SSL_WANT_READ && ret != MBEDTLS_ERR_SSL_WANT_WRITE)
			tls_die(&ssl, verify, ret);

	pfd[0].fd = 0;
	pfd[0].events = POLLIN;
	pfd[1].fd = fd;
	pfd[1].events = POLLIN;
	for (;;) {
		pfd[0].revents = pfd[1].revents = 0;
		if (mbedtls_ssl_get_bytes_avail(&ssl) > 0) {
			pfd[1].revents = POLLIN;
		} else {
			pfd[0].fd = in_open ? 0 : -1;
			if (poll(pfd, 2, -1) < 0) {
				if (errno == EINTR)
					continue;
				status = 1;
				break;
			}
		}
		if (pfd[0].revents & (POLLIN | POLLHUP | POLLERR)) {
			ssize_t n = read(0, buf, sizeof buf);
			if (n < 0 && errno == EINTR)
				continue;
			if (n <= 0) {
				in_open = 0;
			} else {
				size_t off = 0;
				while (off < (size_t)n) {
					ret = mbedtls_ssl_write(&ssl, buf + off, (size_t)n - off);
					if (ret == MBEDTLS_ERR_SSL_WANT_READ || ret == MBEDTLS_ERR_SSL_WANT_WRITE)
						continue;
					if (ret < 0) {
						status = 1;
						goto out;
					}
					off += (size_t)ret;
				}
			}
		}
		if (pfd[1].revents & (POLLIN | POLLHUP | POLLERR)) {
			ret = mbedtls_ssl_read(&ssl, buf, sizeof buf);
			if (ret == MBEDTLS_ERR_SSL_WANT_READ || ret == MBEDTLS_ERR_SSL_WANT_WRITE ||
			    ret == MBEDTLS_ERR_SSL_RECEIVED_NEW_SESSION_TICKET)
				continue;
			if (ret == 0 || ret == MBEDTLS_ERR_SSL_PEER_CLOSE_NOTIFY)
				break;
			if (ret < 0) {
				status = 1;
				break;
			}
			if (write_all(1, buf, (size_t)ret))
				break;
		}
	}
out:
	mbedtls_ssl_close_notify(&ssl);
	close(fd);
	mbedtls_ssl_free(&ssl);
	mbedtls_ssl_config_free(&conf);
	mbedtls_x509_crt_free(&ca);
	mbedtls_psa_crypto_free();
	return status;
}
