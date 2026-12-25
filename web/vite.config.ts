export default { server: { proxy: {
  "/api/rx": "http://rx:8081", "/api/bill": "http://rx:8081", "/api": "http://api:8080",
} } };
