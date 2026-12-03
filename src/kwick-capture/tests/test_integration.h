#pragma once

#include <QObject>

class CaptureIntegrationTest : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void initTestCase();
    void s3MinIO();
    void s3Folders();
    void webDav();
    void sftp();
    void ftp();
    void wrongPassword();
};
