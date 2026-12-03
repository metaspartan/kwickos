#pragma once

#include <QObject>

class CaptureCoreTest : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase();
    void sigv4Suite_data();
    void sigv4Suite();
    void sigv4CanonicalVanilla();
    void sigv4S3Examples();
    void sigv4Encoding();
    void sxcuModernImport();
    void sxcuLegacyImport();
    void sxcuErrors();
    void sxcuMultipart();
    void sxcuBodies();
    void responseParsing();
    void naming();
    void historyIndex();
    void historyDropsMissingAndTemporary();
    void destinationsKeepSecretsOutOfConfig();
    void transferUrls();
    void uploadsCustomWithRetry();
    void uploadsReportErrors();
    void uploadsImgurAndText();
};
