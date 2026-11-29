# A customer's app, as far as the cluster tests need one.
FROM python:3.13-alpine
RUN pip install --no-cache-dir "psycopg[binary]==3.2.10"
COPY server.py /server.py
# What sets one build's code apart from another's. Not variables, which a release's are
# tried with the live version's code as well. See server.py.
ARG MIGRATE=""
ARG QUERY="SELECT total FROM orders"
ARG ANSWER=""
ENV MIGRATE=$MIGRATE QUERY=$QUERY ANSWER=$ANSWER
# A number, because tenant namespaces refuse a pod whose user might be root.
USER 1001
CMD ["python3", "-u", "/server.py"]
