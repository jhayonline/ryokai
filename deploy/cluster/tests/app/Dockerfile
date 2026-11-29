# A customer's app, as far as the cluster tests need one.
FROM python:3.13-alpine
COPY server.py /server.py
# A number, because tenant namespaces refuse a pod whose user might be root.
USER 1001
CMD ["python3", "-u", "/server.py"]
